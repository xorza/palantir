//! [`TabCarry`]: the tab a pointer drag carries, from the chip's drag start to its release.

use std::convert::Infallible;
use std::marker::PhantomData;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag::{Drag, DragPhase};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::recorder::Recorder;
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

/// The state of a widget that carries a tab.
pub(crate) trait HoldsCarry: Default + 'static {
    fn give_up(&mut self);
}

/// Escape gives up the tab a drag carries, which the state `S` of its carrier holds.
#[derive(Debug)]
pub(crate) struct GivesUp<S>(PhantomData<fn(&mut S)>);

impl<S: HoldsCarry> GivesUp<S> {
    /// Hear Escape for `carrier`, which carries a chip of `strip`: in the scope of the strip, which
    /// takes Escape meanwhile, so a dialog around it stays open; and where the record stands, for
    /// an app that moved the focus out of the strip mid-drag.
    pub(crate) fn on_escape(ui: &mut Recorder, strip: WidgetId, carrier: WidgetId) {
        ui.behave(strip, carrier, Self(PhantomData));
        ui.behave_on_shortcut(ESCAPE, carrier, Self(PhantomData));
    }
}

const ESCAPE: Shortcut = Shortcut::key(Key::Escape);

impl<S: HoldsCarry> Behavior for GivesUp<S> {
    type State = S;
    type Event = Infallible;

    fn update(
        &mut self,
        state: &mut S,
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        if let WidgetInput::Key(&press) = input
            && ESCAPE.matches(press)
        {
            state.give_up();
        }
    }
}
