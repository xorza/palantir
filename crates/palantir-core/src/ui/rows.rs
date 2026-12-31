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
use crate::ui::edit_end::EditEnd;
use crate::ui::end_event::EndEvent;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::Recorder;
use crate::ui::routing::came::Came;
use crate::ui::routing::route::{Awaited, EventSource, KeyMatch, OpenEdit, Taker, WidgetEdge};
use crate::ui::routing::to_action::{EventToAction, ToAction};
use crate::ui::value_event::ValueEvent;
use crate::ui::window::Window;

/// A row: an edge of this widget, and the action it is to the app. Each gives the response back, so
/// rows chain:
///
/// ```
/// # use palantir_core::{Response, Ui};
/// enum Action { Open(usize), Pin(usize), Rename(usize) }
///
/// fn rows(button: Response, ui: &mut Ui<Action>, idx: usize) {
///     button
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
/// # use palantir_core::{Response, Ui};
/// fn save(button: Response, ui: &mut Ui<String>, name: &str) {
///     button.on_click(ui, move |_| name.to_owned());
/// }
/// ```
///
/// Its action is the app's, and no other:
///
/// ```compile_fail,E0308
/// # use palantir_core::{Response, Ui};
/// enum Action { Save }
/// fn save(button: Response, ui: &mut Ui<Action>) {
///     button.on_click(ui, |_| "save");
/// }
/// ```
///
/// A row has its widget sense what it waits for, a plain `Block` too: a click, a drag, the wheel. The
/// widget then takes that input from what is beneath it.
///
/// Several rows for one edge all run, in record order. A disabled widget's run for the end of what
/// it had begun alone: a hover or a focus that goes, and a drag cut off.
#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the row, whatever becomes of the response"
)]
impl<E, R> Response<E, R> {
    /// A row of `edge`, which reads what it waits for off what came.
    fn edge_row<A: 'static>(
        self,
        ui: &mut Ui<A>,
        edge: WidgetEdge,
        row: impl Fn(Came<'_>) -> A + 'static,
    ) -> Self {
        ui.ask_sense(self.id, edge.sense());
        ui.row(Awaited::Edge(self.id, edge), move |came, _| Some(row(came)));
        self
    }

    /// A row of what the widget made, which gives `None` for an event it does not wait for. The
    /// closure reads the window too, as a text field's event holds no text.
    fn event_row<A: 'static>(self, ui: &mut Ui<A>, map: impl EventToAction<E, A>) -> Self
    where
        E: 'static,
    {
        let events = Awaited::Event(EventSource::of::<E>(self.id));
        ui.row(events, move |came, window| map(came.event(), window));
        self
    }

    /// A left click, or a key that acts on the widget.
    pub fn on_click<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<Click, A>) -> Self {
        self.edge_row(ui, WidgetEdge::Click(PointerButton::Left), move |came| {
            map(came.click())
        })
    }

    /// The second click of a run; [`Self::on_click`] runs for it too.
    pub fn on_double_click<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<Click, A>) -> Self {
        self.edge_row(ui, WidgetEdge::DoubleClick, move |came| map(came.click()))
    }

    /// A right click.
    pub fn on_right_click<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<Click, A>) -> Self {
        self.edge_row(ui, WidgetEdge::Click(PointerButton::Right), move |came| {
            map(came.click())
        })
    }

    /// `button` went down on the widget.
    pub fn on_press<A: 'static>(
        self,
        ui: &mut Ui<A>,
        button: PointerButton,
        map: impl ToAction<Click, A>,
    ) -> Self {
        self.edge_row(ui, WidgetEdge::Press(button), move |came| map(came.click()))
    }

    /// A step of a drag by `button` that began on the widget.
    pub fn on_drag<A: 'static>(
        self,
        ui: &mut Ui<A>,
        button: PointerButton,
        map: impl ToAction<Drag, A>,
    ) -> Self {
        self.edge_row(ui, WidgetEdge::Drag(button), move |came| map(came.drag()))
    }

    /// The frame's scroll and pinch over the widget: both, or the part its own
    /// [`sense`](crate::Configure::sense) names, as [`Sense::SCROLL_Y`](crate::Sense::SCROLL_Y),
    /// which leaves the rest to what is beneath it. A `Scroll`'s row hears what the scroll itself
    /// takes: nothing along an axis its content fits.
    pub fn on_scroll<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<ScrollInput, A>) -> Self {
        self.edge_row(ui, WidgetEdge::Scroll, move |came| map(came.scroll()))
    }

    /// The pointer came over the widget (`true`) or left it, as [`Self::is_hovered`] says.
    pub fn on_hover<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<bool, A>) -> Self {
        self.edge_row(ui, WidgetEdge::Hover, move |came| map(came.is_on()))
    }

    /// The widget took the focus (`true`) or lost it.
    pub fn on_focus<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<bool, A>) -> Self {
        self.edge_row(ui, WidgetEdge::Focus, move |came| map(came.is_on()))
    }

    /// Have a left click, or a key that acts on the widget, close the innermost overlay recording now:
    /// the `Popup`, `Modal` or `Menu` whose body this
    /// call runs in, as egui's `Ui::close` closes the innermost closable container
    /// (<https://docs.rs/egui/latest/egui/struct.Ui.html#method.close>). The overlay closes after the
    /// widget's own rows ran. A dialog's button and a `MenuItem` close theirs so.
    /// Outside every overlay it does nothing, as a row shown in the main tree has nothing to close.
    /// Refused: a close handle passed into each body, a second route to the same close.
    pub fn closes_overlay(self, ui: &mut Recorder) -> Self {
        ui.close_on_click(self.id);
        self
    }

    /// What the widget makes, whole: a `DockOperation` of a dock, a
    /// `TabOperation` of a tab strip, or what the
    /// [handler](crate::widget::Widget::respond) of a widget of your own hands over.
    pub fn on_event<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<E, A>) -> Self
    where
        E: Clone + 'static,
    {
        self.event_row(ui, move |event, _| Some(map(E::clone(event))))
    }
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the row, whatever becomes of the response"
)]
impl<R> Response<OverlayClose, R> {
    /// The overlay closes: whoever shows it while a flag of its own is up lowers the flag. One a
    /// trigger opens closes by itself.
    pub fn on_close<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<OverlayClose, A>) -> Self {
        self.on_event(ui, map)
    }
}

/// The rows of a widget over a value, a `Checkbox`, a `Slider`,
/// a `TextEdit` or a `TabStrip`. It shows what a gesture
/// reached until the gesture ends, and the app's value from there. Only such a widget has them:
///
/// ```compile_fail,E0599
/// # use palantir_core::{Response, Ui};
/// fn save(button: Response, ui: &mut Ui<bool>) {
///     button.on_change(ui, |on| on);
/// }
/// ```
#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the row, whatever becomes of the response"
)]
impl<E: ValueEvent, R> Response<E, R> {
    /// The value moved, at each step of a gesture: a drag's, a key typed, a tab picked.
    pub fn on_change<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<E::Value, A>) -> Self {
        let id = self.id;
        self.event_row(ui, move |event, window| event.changed(id, window).map(&map))
    }

    /// A gesture ended with the value moved: one undoable edit, for a value taken whole.
    pub fn on_commit<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<E::Value, A>) -> Self {
        let id = self.id;
        self.event_row(ui, move |event, window| {
            event.committed(id, window).map(&map)
        })
    }
}

/// The row of a widget whose edit can end with nothing changed, a `TextEdit` or
/// an `EditableLabel`.
#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the row, whatever becomes of the response"
)]
impl<E: EndEvent, R> Response<E, R> {
    /// The end of an edit, whether it changed the value or not: a search field's Enter runs what it
    /// found, its Escape closes it.
    pub fn on_end<A: 'static>(self, ui: &mut Ui<A>, map: impl ToAction<EditEnd, A>) -> Self {
        self.event_row(ui, move |event, _| event.ended().map(&map))
    }
}

/// The rows of what no widget holds. A key's keeps the place it is recorded at: a press goes to the
/// innermost [input scope](crate::Configure::input_scope) that takes it, so a chord recorded in a
/// page is not heard under a dialog. Outside every scope it is a press no scope on the way to the
/// focus takes: a focused button keeps its Enter.
impl<A: 'static> Ui<A> {
    /// Have `row` take what `on` waits for, heard where the record stands.
    fn row(&mut self, on: Awaited, row: impl Fn(Came<'_>, &Window) -> Option<A> + 'static) {
        let slot = self.parts.rows.push(row);
        self.parts.recorder.route(on, Taker::Row(slot));
    }

    fn key_row(&mut self, on: KeyMatch, map: impl ToAction<KeyPress, A>) {
        self.row(Awaited::Key(on), move |came, _| Some(map(came.key())));
    }

    /// `shortcut` was pressed, its modifiers exactly, OS repeats among them. The open edit hands
    /// over what is typed in it first ([`OpenEdit::Commit`]).
    pub fn on_shortcut(&mut self, shortcut: impl Into<Shortcut>, map: impl ToAction<KeyPress, A>) {
        self.on_shortcut_with(shortcut, OpenEdit::Commit, map);
    }

    /// [`Self::on_shortcut`], saying what becomes of the open edit.
    pub fn on_shortcut_with(
        &mut self,
        shortcut: impl Into<Shortcut>,
        edit: OpenEdit,
        map: impl ToAction<KeyPress, A>,
    ) {
        let shortcut = shortcut.into();
        self.key_row(KeyMatch::Shortcut(shortcut, edit), map);
    }

    /// `key` went down, whatever the modifiers, OS repeats among them.
    pub fn on_key(&mut self, key: Key, map: impl ToAction<KeyPress, A>) {
        self.key_row(KeyMatch::Key(key), map);
    }

    /// `key` came up, or was held as the window lost the keyboard. Not routed: a fact of the
    /// keyboard.
    pub fn on_key_release(&mut self, key: Key, map: impl ToAction<(), A>) {
        self.row(Awaited::KeyUp(key), move |_, _| Some(map(())));
    }

    /// Every press that comes, whoever it is for, but one an overlay cuts off from the layer this
    /// is recorded in.
    pub fn on_keys(&mut self, map: impl ToAction<KeyPress, A>) {
        self.key_row(KeyMatch::Every, map);
    }

    /// The pointer events of `wake`, wherever they land, but one an overlay cuts off from the layer
    /// this is recorded in, and [`PointerEvent::Left`] with any `wake`. A frame's moves come as one,
    /// the last.
    pub fn on_pointer(&mut self, wake: PointerWake, map: impl ToAction<PointerEvent, A>) {
        self.row(Awaited::Pointer(wake), move |came, _| {
            Some(map(came.pointer()))
        });
    }

    /// The person asked to close this window, or to quit the app, as the end of the session does,
    /// which asks every window. With this row the window stays, and comes to the front, unless the
    /// app [closes](crate::UiCommands::close_window) it; with none it closes. The open edit hands over
    /// what is typed in it first. As iced's `exit_on_close_request(false)` with `close_requests`
    /// ([docs](https://docs.rs/iced/latest/iced/window/fn.close_requests.html)).
    pub fn on_close_request(&mut self, map: impl ToAction<(), A>) {
        self.row(Awaited::CloseRequest, move |_, _| Some(map(())));
    }
}
