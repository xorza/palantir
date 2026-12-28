//! The rows an app makes: a [`Response`]'s, for the edges of its widget, and a [`Ui`]'s, for the
//! keys, the pointer and the window.

use crate::primitives::input::interaction::click::Click;
use crate::primitives::input::interaction::drag::Drag;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::interaction::scroll_input::ScrollInput;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::{PointerButton, PointerEvent};
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::Ui;
use crate::ui::edit::Edit;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::Recorder;
use crate::ui::routes::{EdgeTaker, KeyMatch, KeyTaker, OpenEdit, Route, Taker, WidgetEdge};
use crate::ui::row_maps::{Made, RowInput};

/// A row: an edge of this widget, and the action it is to the app. Each gives the response back, so
/// rows chain:
///
/// ```
/// # use palantir::{Button, Configure, Sense, Ui};
/// enum Action { Open(usize), Pin(usize), Rename(usize) }
///
/// fn row(ui: &mut Ui<Action>, idx: usize, name: &str) {
///     Button::new()
///         .id_salt(idx)
///         .label(name)
///         .show(ui)
///         .on_click(ui, move |_| Action::Open(idx))
///         .on_double_click(ui, move |_| Action::Rename(idx))
///         .on_right_click(ui, move |_| Action::Pin(idx));
/// }
/// ```
///
/// The closure runs only when the edge comes, ahead of the next record, and its action is one
/// [`App::update`](crate::App::update) takes. It owns what it needs, as an id: it outlives the
/// record, so it borrows nothing of the app:
///
/// ```compile_fail,E0521
/// # use palantir::{Button, Ui};
/// fn save(ui: &mut Ui<String>, name: &str) {
///     Button::new().show(ui).on_click(ui, move |_| name.to_owned());
/// }
/// ```
///
/// Its action is the app's, and no other:
///
/// ```compile_fail,E0308
/// # use palantir::{Button, Ui};
/// enum Action { Save }
/// fn save(ui: &mut Ui<Action>) {
///     Button::new().show(ui).on_click(ui, |_| "save");
/// }
/// ```
///
/// Several rows for one edge all run, in record order. A disabled widget's run for the end of what
/// it had begun alone: a hover or a focus that goes, and a drag cut off.
#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the row, whatever becomes of the response"
)]
impl<E> Response<E> {
    fn row<A: 'static>(
        self,
        ui: &mut Ui<A>,
        edge: WidgetEdge,
        map: impl Fn(RowInput<'_>) -> A + 'static,
    ) -> Self {
        let slot = ui.maps.push(move |input| Some(map(input)));
        ui.recorder
            .routes
            .push(Route::Edge(self.id, edge, EdgeTaker::Map(slot)));
        self
    }

    /// A row of what the widget made, which gives `None` for an event of another kind.
    pub(crate) fn event_row<A: 'static>(
        self,
        ui: &mut Ui<A>,
        map: impl Fn(Made<'_>) -> Option<A> + 'static,
    ) -> Self {
        let slot = ui.maps.push(move |input| map(input.event()));
        ui.recorder
            .routes
            .push(Route::Event(self.id, Taker::Map(slot)));
        self
    }

    /// A left click, or a key that acts on the widget.
    pub fn on_click<A: 'static>(self, ui: &mut Ui<A>, map: impl Fn(Click) -> A + 'static) -> Self {
        self.row(ui, WidgetEdge::Click(PointerButton::Left), move |input| {
            map(input.click())
        })
    }

    /// The second click of a run; [`Self::on_click`] runs for it too.
    pub fn on_double_click<A: 'static>(
        self,
        ui: &mut Ui<A>,
        map: impl Fn(Click) -> A + 'static,
    ) -> Self {
        self.row(ui, WidgetEdge::DoubleClick, move |input| map(input.click()))
    }

    /// A right click.
    pub fn on_right_click<A: 'static>(
        self,
        ui: &mut Ui<A>,
        map: impl Fn(Click) -> A + 'static,
    ) -> Self {
        self.row(ui, WidgetEdge::Click(PointerButton::Right), move |input| {
            map(input.click())
        })
    }

    /// `button` went down on the widget.
    pub fn on_press<A: 'static>(
        self,
        ui: &mut Ui<A>,
        button: PointerButton,
        map: impl Fn(Click) -> A + 'static,
    ) -> Self {
        self.row(ui, WidgetEdge::Press(button), move |input| {
            map(input.click())
        })
    }

    /// A step of a drag by `button` that began on the widget, which senses
    /// [`Sense::DRAG`](crate::Sense::DRAG).
    pub fn on_drag<A: 'static>(
        self,
        ui: &mut Ui<A>,
        button: PointerButton,
        map: impl Fn(Drag) -> A + 'static,
    ) -> Self {
        self.row(ui, WidgetEdge::Drag(button), move |input| map(input.drag()))
    }

    /// The frame's scroll and pinch over the widget, which senses
    /// [`Sense::SCROLL`](crate::Sense::SCROLL) or [`Sense::PINCH`](crate::Sense::PINCH).
    pub fn on_scroll<A: 'static>(
        self,
        ui: &mut Ui<A>,
        map: impl Fn(ScrollInput) -> A + 'static,
    ) -> Self {
        self.row(ui, WidgetEdge::Scroll, move |input| map(input.scroll()))
    }

    /// The pointer came over the widget (`true`) or left it, as [`Self::hovered`] says.
    pub fn on_hover<A: 'static>(self, ui: &mut Ui<A>, map: impl Fn(bool) -> A + 'static) -> Self {
        self.row(ui, WidgetEdge::Hover, move |input| map(input.level()))
    }

    /// The widget took the focus (`true`) or lost it.
    pub fn on_focus<A: 'static>(self, ui: &mut Ui<A>, map: impl Fn(bool) -> A + 'static) -> Self {
        self.row(ui, WidgetEdge::Focus, move |input| map(input.level()))
    }

    /// Have a left click, or a key that acts on the widget, close the innermost overlay recording now:
    /// the [`Popup`](crate::Popup), [`Modal`](crate::Modal) or [`Menu`](crate::Menu) whose body this
    /// call runs in, as egui's `Ui::close` closes the innermost closable container
    /// (<https://docs.rs/egui/latest/egui/struct.Ui.html#method.close>). The overlay closes after the
    /// widget's own rows ran. A dialog's button and a [`MenuItem`](crate::MenuItem) close theirs so.
    /// Outside every overlay it does nothing, as a row shown in the main tree has nothing to close.
    /// Refused: a close handle passed into each body, a second route to the same close.
    pub fn closes_overlay(self, ui: &mut Recorder) -> Self {
        ui.close_on_click(self.id);
        self
    }

    /// What the widget makes, whole: a [`DockOperation`](crate::DockOperation) of a dock, a
    /// [`TabOperation`](crate::TabOperation) of a tab strip, or what the
    /// [handler](crate::widget::Widget::respond) of a widget of your own hands over.
    pub fn on_event<A: 'static>(self, ui: &mut Ui<A>, map: impl Fn(E) -> A + 'static) -> Self
    where
        E: Clone + 'static,
    {
        self.event_row(ui, move |made| {
            made.event.downcast_ref::<E>().cloned().map(&map)
        })
    }
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the row, whatever becomes of the response"
)]
impl Response<OverlayClose> {
    /// The overlay closes: whoever shows it while a flag of its own is up lowers the flag. One a
    /// trigger opens closes by itself.
    pub fn on_close<A: 'static>(
        self,
        ui: &mut Ui<A>,
        map: impl Fn(OverlayClose) -> A + 'static,
    ) -> Self {
        self.on_event(ui, map)
    }
}

/// The rows of a widget over a value, a [`Checkbox`](crate::Checkbox) or a
/// [`Slider`](crate::Slider). It shows what a gesture reached until the gesture ends, and the app's
/// value from there. Only such a widget has them:
///
/// ```compile_fail,E0599
/// # use palantir::{Button, Ui};
/// fn save(ui: &mut Ui<bool>) {
///     Button::new().show(ui).on_change(ui, |on| on);
/// }
/// ```
#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the row, whatever becomes of the response"
)]
impl<T: Clone + 'static> Response<Edit<T>> {
    /// The value moved, at each step of a gesture ([`Edit::Changed`]).
    pub fn on_change<A: 'static>(self, ui: &mut Ui<A>, map: impl Fn(T) -> A + 'static) -> Self {
        self.event_row(ui, move |made| match made.event.downcast_ref()? {
            Edit::Changed(value) => Some(map(T::clone(value))),
            Edit::Committed(_) => None,
        })
    }

    /// A gesture ended with the value moved: one undoable edit ([`Edit::Committed`]).
    pub fn on_commit<A: 'static>(self, ui: &mut Ui<A>, map: impl Fn(T) -> A + 'static) -> Self {
        self.event_row(ui, move |made| match made.event.downcast_ref()? {
            Edit::Committed(value) => Some(map(T::clone(value))),
            Edit::Changed(_) => None,
        })
    }
}

/// The rows of what no widget holds. A key's keeps the place it is recorded at: a press goes to the
/// innermost [input scope](crate::Configure::input_scope) that takes it, so a chord recorded in a
/// page is not heard under a dialog. Outside every scope it is a press no scope on the way to the
/// focus takes: a focused button keeps its Enter.
impl<A: 'static> Ui<A> {
    fn key_row(&mut self, on: KeyMatch, map: impl Fn(KeyPress) -> A + 'static) {
        let slot = self.maps.push(move |input| Some(map(input.key())));
        let reader = self.key_reader();
        self.recorder
            .routes
            .push(Route::Key(on, reader, KeyTaker::Map(slot)));
    }

    /// `shortcut` was pressed, its modifiers exactly, OS repeats among them. The open edit hands
    /// over what is typed in it first ([`OpenEdit::Commit`]).
    pub fn on_shortcut(
        &mut self,
        shortcut: impl Into<Shortcut>,
        map: impl Fn(KeyPress) -> A + 'static,
    ) {
        self.on_shortcut_with(shortcut, OpenEdit::Commit, map);
    }

    /// [`Self::on_shortcut`], saying what becomes of the open edit.
    pub fn on_shortcut_with(
        &mut self,
        shortcut: impl Into<Shortcut>,
        edit: OpenEdit,
        map: impl Fn(KeyPress) -> A + 'static,
    ) {
        let shortcut = shortcut.into();
        self.key_row(KeyMatch::Shortcut(shortcut, edit), map);
    }

    /// `key` went down, whatever the modifiers, OS repeats among them.
    pub fn on_key(&mut self, key: Key, map: impl Fn(KeyPress) -> A + 'static) {
        self.key_row(KeyMatch::Key(key), map);
    }

    /// `key` came up, or was held as the window lost the keyboard. Not routed: a fact of the
    /// keyboard.
    pub fn on_key_release(&mut self, key: Key, map: impl Fn() -> A + 'static) {
        let slot = self.maps.push(move |_| Some(map()));
        self.recorder.routes.push(Route::KeyUp(key, slot));
    }

    /// Every press that comes, whoever it is for, but one an overlay cuts off from the layer this
    /// is recorded in.
    pub fn on_keys(&mut self, map: impl Fn(KeyPress) -> A + 'static) {
        self.key_row(KeyMatch::Every, map);
    }

    /// The pointer events of `wake`, wherever they land, but one an overlay cuts off from the layer
    /// this is recorded in. A frame's moves come as one, the last.
    pub fn on_pointer(&mut self, wake: PointerWake, map: impl Fn(PointerEvent) -> A + 'static) {
        let slot = self.maps.push(move |input| Some(map(input.pointer())));
        let plane = self.key_reader().plane;
        self.recorder
            .routes
            .push(Route::Pointer(wake, plane, Taker::Map(slot)));
    }

    /// The person asked to close this window, or to quit the app, as the end of the session does,
    /// which asks every window. With this row the window stays, and comes to the front, unless the
    /// app [closes](crate::UiCommands::close_window) it; with none it closes. The open edit hands over
    /// what is typed in it first. As iced's `exit_on_close_request(false)` with `close_requests`
    /// ([docs](https://docs.rs/iced/latest/iced/window/fn.close_requests.html)).
    pub fn on_close_request(&mut self, map: impl Fn() -> A + 'static) {
        let slot = self.maps.push(move |_| Some(map()));
        self.recorder.routes.push(Route::CloseRequest(slot));
    }
}
