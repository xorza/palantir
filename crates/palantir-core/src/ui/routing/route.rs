//! [`Route`]: what a record waits for, and who takes it.

use crate::common::type_slots::Slot;
use crate::input::Input;
use crate::input::key_reader::KeyReader;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::{KeyClass, KeyFilter};
use crate::primitives::input::key_scope::Keystroke;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::routing::erased_event::EventType;
use crate::ui::routing::handler_store::HandlerAt;
use crate::ui::routing::widget_input::WidgetInput;

/// Who takes what, and where the record stood as it was made: the plane and the scope a key or a
/// watched pointer is heard from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Route {
    pub(super) on: Awaited,
    pub(super) at: KeyReader,
    pub(super) to: Taker,
}

/// What a route waits for: what a handler [may](crate::widget::On), and what only a row or an
/// overlay does.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Awaited {
    /// One edge of a widget, for a row or the overlay it closes.
    Edge(WidgetId, WidgetEdge),
    /// Whatever input reaches a widget, for its handler.
    Input(WidgetId),
    /// The events of one type a widget makes.
    Event(EventSource),
    Key(KeyMatch),
    KeyUp(Key),
    /// The pointer events of a set, wherever they land.
    Pointer(PointerWake),
    /// The focus came to this widget or to one in it.
    FocusIn(WidgetId),
    /// A press of any button that began and ended on this barrier, also a disabled one.
    Outside(WidgetId),
    /// Escape, where it is granted to this overlay itself, also a disabled one.
    Escape(WidgetId),
    CloseRequest,
}

/// Who takes it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Taker {
    Row(Slot),
    Handler(HandlerAt),
    /// The widget the maker of the event is a part of, whose own event it is then.
    Whole(WidgetId),
    /// The overlay it asks to close, and how.
    Close(WidgetId, OverlayClose),
    /// The widget the key clicks.
    Click(WidgetId),
}

/// The events of one type a widget makes: a widget may make several, as a number field its own and
/// its editor's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EventSource {
    pub(super) widget: WidgetId,
    pub(super) event: EventType,
}

/// An edge of one widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WidgetEdge {
    Press(PointerButton),
    Click(PointerButton),
    /// The second click of a run.
    DoubleClick,
    Drag(PointerButton),
    Scroll,
    Hover,
    Focus,
}

impl WidgetEdge {
    /// What a widget senses for the edge to come to it.
    pub(crate) const fn sense(self) -> Sense {
        match self {
            Self::Press(_) | Self::Click(_) | Self::DoubleClick => Sense::CLICK,
            Self::Drag(_) => Sense::DRAG,
            Self::Scroll => Sense::WHEEL,
            Self::Hover => Sense::HOVER,
            Self::Focus => Sense::NONE,
        }
    }
}

/// Who reads a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyReaders {
    All,
    /// The rows alone, as the handlers got the text it is a piece of.
    Rows,
}

/// A press a route takes, where it is granted to the route's reader.
#[derive(Clone, Copy, Debug)]
pub(crate) enum KeyMatch {
    /// The chord, its modifiers exactly; the open edit first does as it says.
    Shortcut(Shortcut, OpenEdit),
    /// The key, whatever the modifiers.
    Key(Key),
    /// Every press of the reader's plane, granted or not.
    Every,
    /// The chord, on the reader's plane, granted or not.
    Overheard(Shortcut),
    /// A strike of a class, no repeat, while the focus is in the widget.
    Strike(KeyFilter, WidgetId),
    /// A press of a class while the focus is in the widget.
    Within(KeyFilter, WidgetId),
}

/// What becomes of an edit in progress as a chord's row acts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenEdit {
    /// It hands over what is typed first and goes on, so what the chord saves or runs has it, as
    /// AppKit's [`commitEditing`](https://developer.apple.com/documentation/appkit/nseditor).
    #[default]
    Commit,
    /// It is left alone, for a chord that reads no value: a zoom must not apply half a number.
    Keep,
}

impl Route {
    /// The one table of who may take what (`src/ui/AGENTS.md`, **A route is what it waits for**).
    ///
    /// # Panics
    ///
    /// With debug asserts, where `to` cannot take `on`: as the record makes the route, not once its
    /// edge comes.
    pub(super) fn new(on: Awaited, at: KeyReader, to: Taker) -> Self {
        debug_assert!(on.is_for(to), "{to:?} cannot take {on:?}");
        Self { on, at, to }
    }

    /// Whether `press` is one this waits for with the focus where it is: what has a frame come for it.
    /// Who it is granted to is settled as it is handed out ([`Self::takes_press`]).
    pub(super) fn awaits_press(&self, press: KeyPress, input: &Input) -> bool {
        match self.on {
            Awaited::Key(on) => {
                on.matches(press) && on.focus_holder().is_none_or(|id| input.is_focus_within(id))
            }
            Awaited::Escape(_) => Shortcut::key(Key::Escape).matches(press),
            Awaited::Input(id) => input.is_granted_to(Keystroke::Press(press), id),
            _ => false,
        }
    }

    /// Whether `press` is for this route, by the focus and the scopes `input` holds now: none but one
    /// it [awaits](Self::awaits_press).
    pub(super) fn takes_press(
        &self,
        press: KeyPress,
        readers: KeyReaders,
        input: &mut Input,
    ) -> bool {
        if !self.awaits_press(press, input) {
            return false;
        }
        match self.on {
            Awaited::Key(KeyMatch::Every | KeyMatch::Overheard(_)) => input.hears(self.at.plane),
            Awaited::Key(KeyMatch::Within(_, id)) => {
                !input.is_disabled(id) && input.is_granted(press, self.at)
            }
            Awaited::Key(_) => input.is_granted(press, self.at),
            Awaited::Escape(overlay) => input.is_granted_to(Keystroke::Press(press), overlay),
            Awaited::Input(id) => readers == KeyReaders::All && !input.is_disabled(id),
            _ => false,
        }
    }
}

impl Awaited {
    const fn is_for(self, to: Taker) -> bool {
        match self {
            Self::Edge(..) => matches!(to, Taker::Row(_) | Taker::Close(..)),
            Self::Input(_) | Self::FocusIn(_) => matches!(to, Taker::Handler(_)),
            Self::Event(_) => matches!(to, Taker::Row(_) | Taker::Handler(_) | Taker::Whole(_)),
            Self::Key(KeyMatch::Strike(..)) => matches!(to, Taker::Click(_)),
            Self::Key(_) | Self::Pointer(_) => matches!(to, Taker::Row(_) | Taker::Handler(_)),
            Self::KeyUp(_) | Self::CloseRequest => matches!(to, Taker::Row(_)),
            Self::Outside(_) | Self::Escape(_) => matches!(to, Taker::Close(..)),
        }
    }
}

impl EventSource {
    pub(crate) const fn of<E: 'static>(widget: WidgetId) -> Self {
        Self {
            widget,
            event: EventType::of::<E>(),
        }
    }
}

impl WidgetEdge {
    pub(super) fn takes(self, input: &WidgetInput<'_>) -> bool {
        match (self, input) {
            (Self::Press(want), WidgetInput::Press(button, _))
            | (Self::Click(want), WidgetInput::Click(button, _))
            | (Self::Drag(want), WidgetInput::Drag(button, _)) => want == *button,
            (Self::DoubleClick, WidgetInput::Click(PointerButton::Left, click)) => click.count == 2,
            (Self::Scroll, WidgetInput::Scroll(_))
            | (Self::Hover, WidgetInput::Hover(_))
            | (Self::Focus, WidgetInput::Focus(_)) => true,
            _ => false,
        }
    }
}

impl KeyMatch {
    /// Whether the press is one this waits for, wherever it is granted.
    pub(super) fn matches(&self, press: KeyPress) -> bool {
        match *self {
            Self::Shortcut(shortcut, _) | Self::Overheard(shortcut) => shortcut.matches(press),
            Self::Key(key) => key.same_key(press.key),
            Self::Every => true,
            Self::Strike(classes, _) => {
                !press.repeat
                    && matches!(press.class(), KeyClass::Space | KeyClass::Enter)
                    && classes.takes(press.class())
            }
            Self::Within(classes, _) => classes.takes(press.class()),
        }
    }

    /// The widget the focus has to be in, for one that asks it.
    pub(crate) const fn focus_holder(&self) -> Option<WidgetId> {
        match *self {
            Self::Strike(_, id) | Self::Within(_, id) => Some(id),
            Self::Shortcut(..) | Self::Key(_) | Self::Every | Self::Overheard(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::common::type_slots::Slot;
    use crate::input::key_reader::KeyReader;
    use crate::internals::panic_probe;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::key_class::KeyFilter;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::pointer_wake::PointerWake;
    use crate::scene::plane::Plane;
    use crate::ui::overlay_close::OverlayClose;
    use crate::ui::routing::handler_store::HandlerStore;
    use crate::ui::routing::route::{Awaited, EventSource, KeyMatch, Route, Taker, WidgetEdge};

    /// Every pair of what a route waits for and who takes it: a route is made of the ones marked,
    /// and the others panic as it is made.
    #[test]
    fn a_route_is_made_of_a_pair_that_can_meet_alone() {
        let id = WidgetId::from_hash("a");
        let handler = HandlerStore::default().hold_input(id, (), |(), (): &mut (), _, ctx| {
            ctx.events.push(());
        });
        let takers = [
            Taker::Row(Slot { store: 0, idx: 0 }),
            Taker::Handler(handler),
            Taker::Whole(id),
            Taker::Close(id, OverlayClose::Dismissed),
            Taker::Click(id),
        ];
        let at = KeyReader {
            plane: Plane::MAIN,
            parent: None,
        };
        // One mark a taker: a row, a handler, a whole, a close, a click.
        for (on, marks) in [
            (Awaited::Edge(id, WidgetEdge::Hover), "x..x."),
            (Awaited::Input(id), ".x..."),
            (Awaited::Event(EventSource::of::<()>(id)), "xxx.."),
            (Awaited::Key(KeyMatch::Every), "xx..."),
            (
                Awaited::Key(KeyMatch::Strike(KeyFilter::SPACE, id)),
                "....x",
            ),
            (Awaited::KeyUp(Key::Home), "x...."),
            (Awaited::Pointer(PointerWake::MOVE), "xx..."),
            (Awaited::FocusIn(id), ".x..."),
            (Awaited::Outside(id), "...x."),
            (Awaited::Escape(id), "...x."),
            (Awaited::CloseRequest, "x...."),
        ] {
            let made: String = takers
                .iter()
                .map(|&to| match panic_probe::caught(|| Route::new(on, at, to)) {
                    Ok(_) => 'x',
                    Err(message) => {
                        assert!(message.contains("cannot take"), "{message}");
                        '.'
                    }
                })
                .collect();
            assert_eq!(made, marks, "{on:?}");
        }
    }
}
