//! [`Routes`]: where each edge of a recorded frame goes.

use crate::input::Input;
use crate::input::key_reader::KeyReader;
use crate::input::listens::Listens;
use crate::primitives::input::key_scope::Keystroke;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::PointerEvent;
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::routing::handler_store::HandlerStore;
use crate::ui::routing::route::{Awaited, KeyMatch, Route, Taker};

/// What a record routed, but for the closures of its rows: kept until the next record, as the tree
/// is, over paint-only frames too, so an edge meets the frame on the screen. As GPUI calls the
/// listeners of its `rendered_frame`
/// ([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)). Its buffers keep their
/// capacity from record to record.
#[derive(Debug, Default)]
pub struct Routes {
    /// In record order.
    list: Vec<Route>,
    /// What the [`Awaited::Pointer`]s of the list take, as each move of the pointer asks.
    pointer: PointerWake,
    pub(crate) handlers: HandlerStore,
}

impl Listens for Routes {
    fn hears_press(&self, press: KeyPress, input: &Input) -> bool {
        self.list.iter().any(|route| match route.on {
            Awaited::Key(on) => {
                on.matches(press) && on.focus_holder().is_none_or(|id| input.is_focus_within(id))
            }
            Awaited::Escape(_) => Shortcut::key(Key::Escape).matches(press),
            Awaited::Input(id) => input.is_granted_to(Keystroke::Press(press), id),
            _ => false,
        })
    }

    fn names_press(&self, press: KeyPress) -> bool {
        self.list.iter().any(|route| match route.on {
            Awaited::Key(on) => match on {
                KeyMatch::Shortcut(..) | KeyMatch::Key(_) | KeyMatch::Overheard(_) => {
                    on.matches(press)
                }
                KeyMatch::Every | KeyMatch::Strike(..) | KeyMatch::Within(..) => false,
            },
            _ => false,
        })
    }

    fn hears_release(&self, key: Key) -> bool {
        self.list
            .iter()
            .any(|route| matches!(route.on, Awaited::KeyUp(of) if of.same_key(key)))
    }

    fn hears_pointer(&self, event: PointerEvent) -> bool {
        self.pointer.takes(event)
    }
}

impl Routes {
    pub(crate) fn clear(&mut self) {
        self.list.clear();
        self.pointer = PointerWake::NONE;
        self.handlers.clear();
    }

    /// Have `to` take what `on` waits for, heard at `at`.
    pub(crate) fn push(&mut self, on: Awaited, at: KeyReader, to: Taker) {
        if let Awaited::Pointer(wake) = on {
            self.pointer = self.pointer.union(wake);
        }
        self.list.push(Route::new(on, at, to));
    }

    pub(super) fn get(&self, idx: usize) -> Option<Route> {
        self.list.get(idx).copied()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = Route> + '_ {
        self.list.iter().copied()
    }
}
