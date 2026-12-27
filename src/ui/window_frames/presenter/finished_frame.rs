//! [`FinishedFrame`]: a recorded frame as the presenter reads it.

use crate::damage::dirty_backdrops::DirtyBackdrops;
use crate::diagnostics::DebugOverlayConfig;
use crate::diagnostics::gpu_pass_stats::GpuPassStats;
use crate::effect::effect_registry::EffectRegistry;
use crate::gpu::gpu_paint::gpu_views::GpuViews;
use crate::primitives::color::RgbaF32;
use crate::renderer::frontend::FrameScene;
use crate::ui::recorder::Recorder;
use crate::ui::window_frames::screenshot_lane::ScreenshotLane;

/// The frame as the [`Presenter`](crate::ui::window_frames::presenter::Presenter) reads it: nothing
/// here can change it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FinishedFrame<'a> {
    pub(super) scene: FrameScene<'a>,
    /// The backdrops the frame's damage touched.
    pub(super) dirty: &'a DirtyBackdrops,
    pub(super) clear: RgbaF32,
    pub(super) debug: DebugOverlayConfig,
    pub(super) effects: &'a EffectRegistry,
    pub(super) gpu_views: &'a GpuViews,
}

/// A finished frame, where its submit writes the GPU's times, and the images the window is asked for.
#[derive(Debug)]
pub(crate) struct PresentParts<'a> {
    pub(crate) frame: FinishedFrame<'a>,
    pub(super) stats: &'a mut GpuPassStats,
    pub(super) screenshots: &'a mut ScreenshotLane,
}

impl<'a> PresentParts<'a> {
    pub(crate) fn new(recorder: &'a mut Recorder, dirty: &'a DirtyBackdrops) -> Self {
        let Recorder { window, forest, .. } = recorder;
        Self {
            frame: FinishedFrame {
                scene: FrameScene {
                    forest,
                    layout: &window.input.arranged.layout,
                    cascade: &window.input.arranged.cascade,
                    stamp: window.clock.stamp(),
                },
                dirty,
                clear: window.window_theme.shown().window_bg,
                debug: window.settings.debug_overlay,
                effects: window.resources.effects(),
                gpu_views: &window.memory.gpu_views,
            },
            stats: &mut window.host.gpu_pass_stats,
            screenshots: &mut window.host.screenshots,
        }
    }
}
