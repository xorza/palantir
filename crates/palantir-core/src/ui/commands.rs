//! [`Commands`], what an app's `update` asks to have done, and [`UiCommands`], those of them that
//! name no action.

use std::collections::VecDeque;
use std::fmt;
use std::mem;
use std::ops::{Deref, DerefMut};

use crate::input::Input;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::tab_end::TabEnd;
use crate::primitives::paint::image::Image;
use crate::ui::edit_end::EditEnd;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::window::Window;
use crate::window::error::ScreenshotError;
use crate::window::screenshot::Screenshot;
use crate::window::window_config::WindowConfig;
use crate::window::window_token::WindowToken;

/// What an [`App::update`](crate::App::update) asks for, carried out in the order asked once it
/// returns, ahead of the record. What a command brings back is an action of the same frame, handed
/// to `update` again: what a field commits as a [`focus`](UiCommands::focus) leaves it, a pasted
/// text, a [`send`](Self::send). Derefs to [`UiCommands`].
///
/// As iced's `Task` (`focus`, `scroll_to`, `window::close`) and Bevy's `Commands`, whose queue is
/// applied in sequence later
/// ([docs](https://docs.rs/bevy_ecs/latest/bevy_ecs/system/struct.Commands.html)); asked through a
/// borrow, not returned, so a frame allocates nothing.
pub struct Commands<A> {
    ui: UiCommands,
    /// What each [`Command::Ask`] of `ui` stands for, in order.
    asks: VecDeque<Ask<A>>,
    skip: bool,
}

/// What a read of the app's own brings back, as an action.
pub type Answer<T, A> = Box<dyn FnOnce(T) -> A>;

/// A command whose outcome is an action.
#[doc(hidden)]
pub enum Ask<A> {
    Send(A),
    PasteText(Answer<String, A>),
    PasteImage(Answer<Image, A>),
    Screenshot {
        region: Option<Rect>,
        map: Answer<Result<Screenshot, ScreenshotError>, A>,
    },
}

impl<A> fmt::Debug for Ask<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Send(_) => "Send",
            Self::PasteText(_) => "PasteText",
            Self::PasteImage(_) => "PasteImage",
            Self::Screenshot { .. } => "Screenshot",
        };
        f.debug_struct(name).finish_non_exhaustive()
    }
}

impl<A> Default for Commands<A> {
    fn default() -> Self {
        Self {
            ui: UiCommands::default(),
            asks: VecDeque::new(),
            skip: false,
        }
    }
}

impl<A> fmt::Debug for Commands<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Commands")
            .field("ui", &self.ui)
            .field("asks", &self.asks.len())
            .field("skip", &self.skip)
            .finish()
    }
}

impl<A> Deref for Commands<A> {
    type Target = UiCommands;

    fn deref(&self) -> &UiCommands {
        &self.ui
    }
}

impl<A> DerefMut for Commands<A> {
    fn deref_mut(&mut self) -> &mut UiCommands {
        &mut self.ui
    }
}

impl<A> Commands<A> {
    fn ask(&mut self, ask: Ask<A>) {
        self.asks.push_back(ask);
        self.ui.push(Command::Ask);
    }

    /// Hand `action` to `update` again, after what the commands ahead of it bring back.
    pub fn send(&mut self, action: A) {
        self.ask(Ask::Send(action));
    }

    /// Read the clipboard's text and hand it back; nothing where it holds none or refuses the read.
    pub fn paste_text(&mut self, map: impl FnOnce(String) -> A + 'static) {
        self.ask(Ask::PasteText(Box::new(map)));
    }

    /// Read the clipboard's image and hand it back; nothing where it holds none or refuses the
    /// read.
    pub fn paste_image(&mut self, map: impl FnOnce(Image) -> A + 'static) {
        self.ask(Ask::PasteImage(Box::new(map)));
    }

    /// Take an image of this frame, or of the next that paints: the whole window for `None`, else
    /// `region` in logical pixels, clamped to the window that frame paints. It comes back in a frame
    /// after the device finishes the copy, one a frame, in the order asked. A frame paints in full
    /// where it is asked for one.
    ///
    /// `map` takes [`ScreenshotError::EmptyRegion`] for a region with no pixel of the window, and
    /// [`ScreenshotError::Full`] while the window owes eight images. A host that paints nothing
    /// answers none.
    ///
    /// # Panics
    ///
    /// When it is carried out, if `region` is not finite.
    pub fn screenshot(
        &mut self,
        region: Option<Rect>,
        map: impl FnOnce(Result<Screenshot, ScreenshotError>) -> A + 'static,
    ) {
        self.ask(Ask::Screenshot {
            region,
            map: Box::new(map),
        });
    }

    /// Leave the window as it shows: the actions changed nothing in it. The frame then records
    /// nothing, if every `update` of it asked so and nothing else needs the record: no command, no
    /// widget with a state of its own, no hover, press or focus that moved, no animation. The other
    /// windows do not follow either. An app that never asks is always right; a wrong ask leaves the
    /// window stale until its next record, and panics in a `Harness`.
    pub const fn skip_record(&mut self) {
        self.skip = true;
    }

    #[doc(hidden)]
    pub const fn take_skip(&mut self) -> bool {
        mem::replace(&mut self.skip, false)
    }

    #[doc(hidden)]
    pub fn next_command(&mut self) -> Option<Command> {
        self.ui.next()
    }

    #[doc(hidden)]
    pub fn next_ask(&mut self) -> Ask<A> {
        self.asks.pop_front().expect("each ask has its command")
    }
}

/// The commands that name no action: all that a widget's handler and a call such as
/// `Menu::open` need.
#[derive(Debug, Default)]
pub struct UiCommands {
    list: VecDeque<Command>,
}

/// A change of what a widget keeps as an `S`, by the window as it stands then, which may ask for
/// more: a name for each closure or fn of that shape. Nothing implements it by hand.
pub trait StateChange<S>: FnOnce(&mut S, &Window, &mut UiCommands) + 'static {}

impl<S, F> StateChange<S> for F where F: FnOnce(&mut S, &Window, &mut UiCommands) + 'static {}

/// A [`StateChange`] with its state's type erased.
type WindowChange = Box<dyn FnOnce(&mut Window, &mut UiCommands)>;

/// One thing asked for.
#[doc(hidden)]
pub enum Command {
    /// A change of what a widget keeps, which may ask for more.
    Change(WindowChange),
    Focus(FocusMove),
    CommitEdit,
    EndEdit(WidgetId, EditEnd),
    Click(WidgetId),
    CloseOverlay(WidgetId, OverlayClose),
    OpenWindow(WindowToken, Box<WindowConfig>),
    CloseWindow(WindowToken),
    CopyText(String),
    CopyImage(Image),
    PasteInto(WidgetId),
    TypeInto(WidgetId, String),
    /// The next [`Ask`] of the [`Commands`] around this list.
    Ask,
}

/// A change of the keyboard focus, or of whether its ring shows.
#[derive(Clone, Copy, Debug)]
pub enum FocusMove {
    To(WidgetId),
    Clear,
    Within(WidgetId, TabEnd),
    ToByKey(WidgetId),
    WithinByKey(WidgetId, TabEnd),
    /// The focus stays, and its ring shows.
    ActedByKey,
}

impl FocusMove {
    pub(super) const fn apply(self, input: &mut Input) {
        match self {
            Self::To(id) => input.set_focus(id),
            Self::Clear => input.clear_focus(),
            Self::Within(ancestor, end) => input.set_focus_within(ancestor, end),
            Self::ToByKey(id) => input.move_focus_by_key(id),
            Self::WithinByKey(ancestor, end) => input.enter_focus_by_key(ancestor, end),
            Self::ActedByKey => input.acted_by_key(),
        }
    }
}

impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Change(_) => "Change",
            Self::Focus(_) => "Focus",
            Self::CommitEdit => "CommitEdit",
            Self::EndEdit(..) => "EndEdit",
            Self::Click(_) => "Click",
            Self::CloseOverlay(..) => "CloseOverlay",
            Self::OpenWindow(..) => "OpenWindow",
            Self::CloseWindow(_) => "CloseWindow",
            Self::CopyText(_) => "CopyText",
            Self::CopyImage(_) => "CopyImage",
            Self::PasteInto(_) => "PasteInto",
            Self::TypeInto(..) => "TypeInto",
            Self::Ask => "Ask",
        })
    }
}

impl UiCommands {
    fn push(&mut self, command: Command) {
        self.list.push_back(command);
    }

    pub(crate) fn next(&mut self) -> Option<Command> {
        self.list.pop_front()
    }

    /// Move the keyboard focus to `id`, whatever the [`FocusPolicy`](crate::FocusPolicy). A widget
    /// that cannot take it, one not focusable, disabled or hidden, loses it as the frame ends.
    pub fn focus(&mut self, id: WidgetId) {
        self.push(Command::Focus(FocusMove::To(id)));
    }

    /// Leave nothing focused.
    pub fn clear_focus(&mut self) {
        self.push(Command::Focus(FocusMove::Clear));
    }

    /// Move the focus to the Tab stop at `end` under `ancestor`, as the frame's record leaves them.
    pub fn focus_within(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.push(Command::Focus(FocusMove::Within(ancestor, end)));
    }

    /// [`Self::focus`] for a key a widget read as a move of focus: the ring shows.
    #[doc(hidden)]
    pub fn focus_by_key(&mut self, id: WidgetId) {
        self.push(Command::Focus(FocusMove::ToByKey(id)));
    }

    /// [`Self::focus_within`] for a key a widget read as a move of focus: the ring shows.
    pub(crate) fn focus_within_by_key(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.push(Command::Focus(FocusMove::WithinByKey(ancestor, end)));
    }

    /// A key acted on the focused widget: its ring shows.
    #[doc(hidden)]
    pub fn acted_by_key(&mut self) {
        self.push(Command::Focus(FocusMove::ActedByKey));
    }

    /// Click the widget `id` as a key that acts on it does, whose rows and handler take the click.
    #[doc(hidden)]
    pub fn click(&mut self, id: WidgetId) {
        self.push(Command::Click(id));
    }

    /// Tell the overlay `id` to close, as `how` says.
    #[doc(hidden)]
    pub fn close_overlay(&mut self, id: WidgetId, how: OverlayClose) {
        self.push(Command::CloseOverlay(id, how));
    }

    /// Have the open field hand over what is typed in it; the edit goes on. A shortcut's row does so
    /// first by itself ([`OpenEdit`](crate::OpenEdit)): this is for a save that comes from outside
    /// the window.
    pub fn commit_edit(&mut self) {
        self.push(Command::CommitEdit);
    }

    /// Type `text` into the widget `id`: what a key that opened its editor typed.
    #[doc(hidden)]
    pub fn type_into(&mut self, id: WidgetId, text: &str) {
        self.push(Command::TypeInto(id, text.to_owned()));
    }

    /// End what is being typed in the widget `id`, as `end` says.
    #[doc(hidden)]
    pub fn end_edit(&mut self, id: WidgetId, end: EditEnd) {
        self.push(Command::EndEdit(id, end));
    }

    /// Change what the widget `id` keeps as an `S`, which starts from its default. For a widget of
    /// your own, in the call that opens it or moves it from outside, as `Menu::open`.
    pub fn change_state<S: Default + 'static>(
        &mut self,
        id: WidgetId,
        change: impl FnOnce(&mut S) + 'static,
    ) {
        self.change_state_in(id, |state, _, _| change(state));
    }

    /// [`Self::change_state`] by a [`StateChange`], which reads the window and asks for more.
    #[doc(hidden)]
    pub fn change_state_in<S: Default + 'static>(
        &mut self,
        id: WidgetId,
        change: impl StateChange<S>,
    ) {
        self.push(Command::Change(Box::new(move |window, commands| {
            window.lend_state(id, |window, state| change(state, window, commands));
        })));
    }

    /// Open a window addressed by `token`, unique among live windows. The host applies every
    /// window's opens and closes after the frame, in the order asked, the last for each token
    /// winning. An open of a live `token` is ignored with a warning. A window the platform or the
    /// GPU cannot open is logged and stays closed, so [`Window::is_window_open`] answers `false`. A
    /// `Harness` keeps the command in its `window_commands` and answers `true`
    /// from the next frame on, though it runs no frame of that window; an
    /// `OffscreenHost` keeps the command alone.
    ///
    /// # Panics
    ///
    /// Unless each size `config` holds is positive on both axes, as
    /// [`WindowConfig::with_inner_size`] asks.
    #[track_caller]
    pub fn open_window(&mut self, token: WindowToken, config: WindowConfig) {
        config.validate();
        self.push(Command::OpenWindow(token, Box::new(config)));
    }

    /// Close the window addressed by `token`, applied as [`Self::open_window`] is. Nothing for an
    /// unknown `token`.
    pub fn close_window(&mut self, token: WindowToken) {
        self.push(Command::CloseWindow(token));
    }

    /// Put `text` on the clipboard. It always lands: a system clipboard that refuses it leaves it in
    /// this process, where a paste reads it until another application copies.
    pub fn copy_text(&mut self, text: impl Into<String>) {
        self.push(Command::CopyText(text.into()));
    }

    /// Put `image` on the clipboard, which other applications paste as a picture. It always lands,
    /// as [`Self::copy_text`] does.
    pub fn copy_image(&mut self, image: Image) {
        self.push(Command::CopyImage(image));
    }

    /// Hand the clipboard's text to the widget `id`, as
    /// [`WidgetInput::Pasted`](crate::widget::WidgetInput::Pasted); nothing where it holds none or
    /// refuses the read.
    pub fn paste_into(&mut self, id: WidgetId) {
        self.push(Command::PasteInto(id));
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::ui::commands::{Command, UiCommands};

    /// What a widget asked of the clipboard.
    #[derive(Debug, PartialEq, Eq)]
    pub enum ClipboardAsk {
        Copy(String),
        PasteInto(WidgetId),
    }

    impl UiCommands {
        /// The one command asked, of the clipboard; `None` where nothing was.
        #[track_caller]
        pub fn take_clipboard_ask(&mut self) -> Option<ClipboardAsk> {
            let ask = match self.next()? {
                Command::CopyText(text) => ClipboardAsk::Copy(text),
                Command::PasteInto(id) => ClipboardAsk::PasteInto(id),
                other => panic!("{other:?} asks nothing of the clipboard"),
            };
            assert!(self.list.is_empty(), "one command");
            Some(ask)
        }
    }
}
