//! The arranged sizes a widget's "explicit size beats the default" test reads.

use crate::tests_kit::harness_kit::{self, Ui};
use crate::widgets::panel::Panel;
use glam::UVec2;
use palantir_core::{Configure, Size, SizeSpec, Sizing, WidgetId};
use std::array;

/// Three copies of one widget in a 400×300 `FILL` column: one sized by
/// the caller, one sized `HUG × HUG`, and one left at its default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SizeTrio {
    pub(crate) sized: Size,
    pub(crate) hug: Size,
    pub(crate) default: Size,
}

impl SizeTrio {
    /// Arrange the three copies `show` records, each under the id it is given (`explicit`,
    /// `HUG × HUG`, default `None`), and read their sizes.
    pub(crate) fn of(
        explicit: impl Into<SizeSpec>,
        show: impl Fn(&mut Ui, WidgetId, Option<SizeSpec>),
    ) -> Self {
        let sizes = [
            Some(explicit.into()),
            Some(SizeSpec::new(Sizing::HUG, Sizing::HUG)),
            None,
        ];
        let ids = array::from_fn::<_, 3, _>(|copy| WidgetId::from_hash(("size-trio", copy)));
        let mut h = harness_kit::mono(UVec2::new(400, 300));
        h.frame(|ui| {
            Panel::vstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
                for (id, size) in ids.into_iter().zip(sizes) {
                    show(ui, id, size);
                }
            });
        });
        let [sized, hug, default] = ids.map(|id| h.layout_rect(id).expect("a copy").size);
        Self {
            sized,
            hug,
            default,
        }
    }
}
