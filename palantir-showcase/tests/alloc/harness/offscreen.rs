//! The offscreen host every device-needing audit draws through, so all callers share the target's format, usage and clear color.

use palantir::glam::UVec2;
use palantir::internals;
use palantir::internals::{OwnedTarget, TestGpu};
use palantir::{Assets, FrameReport, OffscreenHost, OffscreenTime, RgbaF32, SystemScale, Ui};

/// One offscreen host and the texture it draws into.
#[derive(Debug)]
pub(crate) struct OffscreenTarget<A> {
    host: OffscreenHost<A>,
    target: OwnedTarget,
}

impl<A: 'static> OffscreenTarget<A> {
    /// Not a `Harness`: the default offscreen path copies its backbuffer onto the target every frame, which keeps a submission in each still frame for the GPU gates to measure. The clock stands still.
    pub(crate) fn new(gpu: &TestGpu, label: &str, surface: UVec2) -> Self {
        let mut host = OffscreenHost::builder(gpu.handles())
            .time(OffscreenTime::Manual)
            .actions()
            .build();
        host.ui_mut().theme_mut().window_bg = RgbaF32::TRANSPARENT;
        let target = gpu.target(label, surface);
        Self { host, target }
    }

    pub(crate) fn assets(&self) -> Assets {
        self.host.assets()
    }

    /// One frame; a caller drains the device after it, outside its count, so the next frame
    /// starts on an idle queue.
    pub(crate) fn frame(
        &mut self,
        dpr: SystemScale,
        record: impl FnMut(&mut Ui<A>),
    ) -> FrameReport {
        self.host.set_system_scale(dpr).frame(
            self.target.as_target(),
            &mut internals::recorded_app(record),
        )
    }
}
