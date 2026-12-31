//! [`Action`], what a row of the tour gives, and the [`Ui`] that names it.

use palantir::{RgbaF32, WidgetId};

use crate::appearance::AppearanceAction;
use crate::knob_action::KnobAction;
use crate::page_states::PageStates;
use crate::pages::controls::ControlsAction;
use crate::pages::dock::DockAction;
use crate::pages::focus::FocusAction;
use crate::pages::gpu_view::GpuViewAction;
use crate::pages::images::ImagesAction;
use crate::pages::motion::MotionAction;
use crate::pages::scroll::ScrollAction;
use crate::pages::tabs::TabsAction;
use crate::pages::text_input::TextInputAction;
use crate::pages::windows::WindowsAction;
use crate::shell_action::ShellAction;

/// What a person does at the tour, taken ahead of the record: a case for each part of it, which has
/// an enum of its own for more than one.
#[derive(Debug)]
pub enum Action {
    Shell(ShellAction),
    Appearance(AppearanceAction),
    Windows(WindowsAction),
    Controls(ControlsAction),
    Dock(DockAction),
    Focus(FocusAction),
    GpuView(GpuViewAction),
    Images(ImagesAction),
    Motion(MotionAction),
    Scroll(ScrollAction),
    Tabs(TabsAction),
    TextInput(TextInputAction),
    /// Put a color first in the recent ones of the colors page.
    KeepColor(RgbaF32),
    /// Flip a bit of the checklist whose ticks are kept under this id.
    Tick {
        ticks: WidgetId,
        bit: u32,
    },
    Knob(KnobAction),
}

impl Action {
    /// A page's own field takes `value`, as a widget over it hands it.
    pub(crate) fn set<T: 'static>(field: fn(&mut PageStates) -> &mut T, value: T) -> Self {
        Self::knob(move |pages| *field(pages) = value)
    }

    /// [`Self::set`] for a value no plain field takes: a place of an array, a step of a number.
    pub(crate) fn knob(change: impl FnOnce(&mut PageStates) + 'static) -> Self {
        Self::Knob(KnobAction::new(change))
    }
}

pub(crate) type Ui = palantir::Ui<Action>;
