//! [`FinishedFrame`]: a recorded frame as the presenter reads it.

use palantir_core::parts::{
    DirtyBackdrops, EffectRegistry, GpuSample, GpuViews, RecorderParts, WindowParts,
};
use palantir_core::widget::Recorder;
use palantir_core::{DebugOverlayConfig, RgbaF32};
use palantir_render::parts::FrameScene;

/// The frame as the [`Presenter`](crate::host::window_frames::presenter::Presenter) reads it: nothing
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
    pub(super) stats: &'a mut GpuSample,
}

impl<'a> PresentParts<'a> {
    pub(crate) fn new(recorder: &'a mut Recorder, dirty: &'a DirtyBackdrops) -> Self {
        let RecorderParts { window, forest, .. } = RecorderParts::of_mut(recorder);
        let window = WindowParts::of_mut(window);
        Self {
            frame: FinishedFrame {
                scene: FrameScene {
                    forest,
                    layout: &window.input.arranged.layout,
                    cascade: &window.input.arranged.cascade,
                    stamp: window.clock.stamp(),
                },
                dirty,
                clear: window.look.theme.shown().base().window_bg,
                debug: window.settings().debug_overlay,
                effects: window.resources.effects(),
                gpu_views: &window.memory.gpu_views,
            },
            stats: GpuSample::of_mut(&mut window.gpu_pass_stats),
        }
    }
}
