//! [`FinishedFrame`]: a recorded frame as the presenter reads it.

use crate::damage::dirty_backdrops::DirtyBackdrops;
use crate::diagnostics::DebugOverlayConfig;
use crate::diagnostics::gpu_pass_stats::GpuPassStats;
use crate::effect::effect_registry::EffectRegistry;
use crate::gpu::gpu_paint::gpu_views::GpuViews;
use crate::primitives::color::RgbaF32;
use crate::renderer::frontend::FrameScene;
use crate::ui::recorder::Recorder;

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

/// A finished frame, and where its submit writes the GPU's times.
#[derive(Debug)]
pub(crate) struct PresentParts<'a> {
    pub(crate) frame: FinishedFrame<'a>,
    pub(super) stats: &'a mut GpuPassStats,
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
                clear: window.look.theme.shown().window_bg,
                debug: window.settings().debug_overlay,
                effects: window.resources.effects(),
                gpu_views: &window.memory.gpu_views,
            },
            stats: &mut window.gpu_pass_stats,
        }
    }
}
