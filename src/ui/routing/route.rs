//! [`Route`]: what a record waits for, and who takes it.

use std::any::TypeId;

use crate::common::type_slots::Slot;
use crate::input::Input;
use crate::input::key_reader::KeyReader;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::{KeyClass, KeyFilter};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::routing::handler_store::HandlerAt;
use crate::ui::routing::widget_input::WidgetInput;

/// Who takes what, and where the record stood as it was made: the plane and the scope a key or a
/// watched pointer is heard from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Route {
    pub(super) on: On,
    pub(super) at: KeyReader,
    pub(super) to: Taker,
}

/// What a route waits for.
#[derive(Clone, Copy, Debug)]
pub(crate) enum On {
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
    /// The focus came to this widget or to one in it from anywhere, as a
    /// [`WidgetInput::Focus`] of `true`: the
    /// [`focusin`](https://w3c.github.io/uievents/#event-type-focusin) of the web.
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
    pub(super) event: TypeId,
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
    pub(super) fn new(on: On, at: KeyReader, to: Taker) -> Self {
        debug_assert!(
            matches!(
                (on, to),
                (On::Edge(..), Taker::Row(_) | Taker::Close(..))
                    | (On::Input(_) | On::FocusIn(_), Taker::Handler(_))
                    | (
                        On::Event(_),
                        Taker::Row(_) | Taker::Handler(_) | Taker::Whole(_)
                    )
                    | (
                        On::Key(_),
                        Taker::Row(_) | Taker::Handler(_) | Taker::Click(_)
                    )
                    | (On::Pointer(_), Taker::Row(_) | Taker::Handler(_))
                    | (On::KeyUp(_) | On::CloseRequest, Taker::Row(_))
                    | (On::Outside(_) | On::Escape(_), Taker::Close(..))
            ),
            "{to:?} cannot take {on:?}"
        );
        Self { on, at, to }
    }

    /// Whether `press` is for this route, by the focus and the scopes `input` holds now.
    pub(super) fn takes_press(
        &self,
        press: KeyPress,
        readers: KeyReaders,
        input: &mut Input,
    ) -> bool {
        match self.on {
            On::Key(on) if on.matches(press) => match on {
                KeyMatch::Every | KeyMatch::Overheard(_) => input.hears(self.at.plane),
                KeyMatch::Strike(_, id) => {
                    input.focus_is_in(id) && input.is_granted(press, self.at)
                }
                KeyMatch::Within(_, id) => {
                    input.focus_is_in(id)
                        && !input.is_disabled(id)
                        && input.is_granted(press, self.at)
                }
                KeyMatch::Shortcut(..) | KeyMatch::Key(_) => input.is_granted(press, self.at),
            },
            On::Escape(overlay) => {
                Shortcut::key(Key::Escape).matches(press)
                    && input.is_granted_to(press.class(), overlay)
            }
            On::Input(id) => {
                readers == KeyReaders::All
                    && input.is_granted_to(press.class(), id)
                    && !input.is_disabled(id)
            }
            _ => false,
        }
    }
}

impl EventSource {
    pub(crate) const fn of<E: 'static>(widget: WidgetId) -> Self {
        Self {
            widget,
            event: TypeId::of::<E>(),
        }
    }
}

impl WidgetEdge {
    pub(super) const fn takes(self, input: &WidgetInput<'_>) -> bool {
        match (self, input) {
            (Self::Press(want), WidgetInput::Press(button, _))
            | (Self::Click(want), WidgetInput::Click(button, _))
            | (Self::Drag(want), WidgetInput::Drag(button, _)) => want.idx() == button.idx(),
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
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::pointer_wake::PointerWake;
    use crate::scene::plane::Plane;
    use crate::ui::overlay_close::OverlayClose;
    use crate::ui::routing::handler_store::HandlerStore;
    use crate::ui::routing::route::{EventSource, KeyMatch, On, Route, Taker, WidgetEdge};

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
            (On::Edge(id, WidgetEdge::Hover), "x..x."),
            (On::Input(id), ".x..."),
            (On::Event(EventSource::of::<()>(id)), "xxx.."),
            (On::Key(KeyMatch::Every), "xx..x"),
            (On::KeyUp(Key::Home), "x...."),
            (On::Pointer(PointerWake::MOVE), "xx..."),
            (On::FocusIn(id), ".x..."),
            (On::Outside(id), "...x."),
            (On::Escape(id), "...x."),
            (On::CloseRequest, "x...."),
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
