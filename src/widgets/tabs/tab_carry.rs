//! [`TabCarry`]: the tab a pointer drag carries, from the chip's drag start to its release.

use std::convert::Infallible;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag::{Drag, DragPhase};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::recorder::Recorder;
use crate::ui::routing::handler::HandlerCtx;
use crate::ui::routing::route::{KeyMatch, On, OpenEdit};
use crate::ui::routing::widget_input::WidgetInput;
use crate::ui::window::Window;

/// The tab a drag carries, by `K`, the key its owner finds it by: a strip's reorder and a dock's
/// move keep one each, so the lifecycle is written once. A carry ends at its release, and with no
/// drop where Escape gave it up or its drag was cut off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TabCarry<K>(Option<K>);

impl<K: Copy + PartialEq> TabCarry<K> {
    pub(crate) const fn carried(self) -> Option<K> {
        self.0
    }

    pub(crate) const fn give_up(&mut self) {
        self.0 = None;
    }

    /// Follow a step of the drag of `chip`, the chip of `tab`. Whether it let go of `tab` here,
    /// which a chip disabled since does not.
    pub(crate) fn follow(&mut self, tab: K, drag: Drag, chip: WidgetId, window: &Window) -> bool {
        match drag.phase {
            DragPhase::Started => {
                self.0 = Some(tab);
                false
            }
            DragPhase::Moved => false,
            DragPhase::Stopped | DragPhase::Cut => {
                let carried = self.0.take_if(|carried| *carried == tab).is_some();
                carried && drag.phase == DragPhase::Stopped && !window.is_disabled(chip)
            }
        }
    }
}

impl<K> Default for TabCarry<K> {
    fn default() -> Self {
        Self(None)
    }
}

/// Have Escape give up the tab `carrier` carries by a drag, a chip of `strip`: in the scope of the
/// strip, which takes Escape meanwhile, so a dialog around it stays open; and where the record
/// stands, for an app that moved the focus out of the strip mid-drag. `give_up` puts the tab down in
/// the carrier's state.
pub(crate) fn give_up_on_escape<S: Default + 'static>(
    ui: &mut Recorder,
    strip: WidgetId,
    carrier: WidgetId,
    give_up: fn(&mut S),
) {
    ui.handle(On::Input(strip), carrier, give_up, put_down);
    ui.handle(
        On::Key(KeyMatch::Shortcut(ESCAPE, OpenEdit::Keep)),
        carrier,
        give_up,
        put_down,
    );
}

fn put_down<S>(
    give_up: &mut fn(&mut S),
    state: &mut S,
    input: WidgetInput<'_>,
    _: &mut HandlerCtx<'_, Infallible>,
) {
    if let WidgetInput::Key(&press) = input
        && ESCAPE.matches(press)
    {
        give_up(state);
    }
}

const ESCAPE: Shortcut = Shortcut::key(Key::Escape);
