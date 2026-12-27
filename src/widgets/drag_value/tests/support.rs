//! The frames a drag test drives.

use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::Ui;
use crate::ui::edit::Edit;
use crate::ui::edit::test_internals::Given;
use crate::widget_core::configure::Configure;
use crate::widgets::drag_value::DragValue;

pub(super) type Settings = for<'a> fn(DragValue<'a, f64>) -> DragValue<'a, f64>;

pub(super) const TYPED: Settings = |d| d;

pub(super) const SCRUB: Settings = |d| d.editable(false);

fn chip(ui: &mut Ui<Edit<f64>>, id: WidgetId, value: f64, set: Settings) {
    set(DragValue::new(value).size((Sizing::fixed(100.0), Sizing::fixed(40.0))))
        .id(id)
        .show(ui)
        .on_event(ui, |edit| *edit);
}

/// One frame of a 100 x 40 chip of an app that takes a number only once it is final.
pub(super) fn deferred_frame(
    h: &mut Harness<Edit<f64>>,
    id: WidgetId,
    canonical: &mut f64,
    set: Settings,
) -> Given<f64> {
    h.frame_deferred(canonical, |ui, &value| chip(ui, id, value, set))
}

/// One frame of a 100 x 40 chip of an app that takes each number.
pub(super) fn live_frame(
    h: &mut Harness<Edit<f64>>,
    id: WidgetId,
    value: &mut f64,
    set: Settings,
) -> Given<f64> {
    h.frame_live(value, |ui, &value| chip(ui, id, value, set))
}
