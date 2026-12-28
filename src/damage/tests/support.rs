//! The window a damage test drives, and the colors it paints with.

use glam::UVec2;

use crate::damage::Damage;
use crate::display::Display;
use crate::display::system_scale::SystemScale;
use crate::display::user_scale::UserScale;
use crate::host::harness::Harness;
use crate::internals::oracle::Oracle;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::paint::chrome::Chrome;
use crate::renderer::render_plan::RenderPlan;
use crate::ui::frame_report::RecordedFrame;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, panel::Panel};

pub(super) const DISPLAY: Display = Display {
    physical: UVec2::new(200, 200),
    system_scale: SystemScale::ONE,
    user_scale: UserScale::ONE,
    pixel_snap: true,
    refresh_millihertz: None,
};

/// A window whose every frame the [`Oracle`] checks.
#[derive(Debug)]
pub(super) struct Rig {
    pub(super) h: Harness,
    oracle: Oracle,
}

impl Rig {
    /// [`Harness::mono`] at `size`.
    pub(super) fn mono(size: UVec2) -> Self {
        Self::of(Harness::mono(size))
    }

    /// [`Harness::cold`] at `size`.
    pub(super) fn cold(size: UVec2) -> Self {
        Self::of(Harness::cold(size))
    }

    pub(super) fn of(h: Harness) -> Self {
        Self {
            h,
            oracle: Oracle::default(),
        }
    }

    /// Run one frame of `f` and return its damage, or `None` when it skips; the previous output is
    /// told valid, so damage is incremental.
    pub(super) fn frame(&mut self, f: impl FnMut(&mut Ui)) -> Option<Damage> {
        self.frame_plan(f).map(|plan| plan.damage)
    }

    /// [`Self::frame`] with the whole plan, its clear color too.
    pub(super) fn frame_plan(&mut self, f: impl FnMut(&mut Ui)) -> Option<RenderPlan> {
        let recorded = self.h.frame_recorded(f);
        self.checked(recorded)
    }

    /// [`Self::frame`] with the previous output lost, as after a failed present.
    pub(super) fn frame_without_baseline(&mut self, f: impl FnMut(&mut Ui)) -> Option<Damage> {
        let recorded = self.h.frame_without_baseline(f);
        self.checked(recorded).map(|plan| plan.damage)
    }

    fn checked(&mut self, recorded: RecordedFrame) -> Option<RenderPlan> {
        self.oracle.check_frame(&self.h, &recorded, "the frame");
        recorded.plan
    }
}

pub(super) const BLUE: RgbaF32 = RgbaF32::srgb(0.2, 0.4, 0.8);

pub(super) const RED: RgbaF32 = RgbaF32::srgb(0.9, 0.4, 0.8);

pub(super) fn one_frame(ui: &mut Ui, color: RgbaF32) {
    Panel::hstack()
        .id(WidgetId::from_hash("root"))
        .show(ui, |ui| {
            Block::new()
                .id(WidgetId::from_hash("a"))
                .size(50.0)
                .chrome(Chrome::new(color))
                .show(ui);
        });
}

pub(super) const TEST_SURFACE: Rect = Rect::new(0.0, 0.0, 100.0, 100.0);
