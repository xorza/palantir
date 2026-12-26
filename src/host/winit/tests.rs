use crate::gpu::error::GpuRequestError;
use crate::gpu::surface::surface_manager::{
    FirstWindow, HostGpuConfig, SurfaceManager, SurfaceStartup,
};
use crate::gpu::surface::window_surface::{Acquired, TargetContents};
use crate::host::winit::error::WinitHostError;
use crate::host::winit::finish_run;
use crate::host::winit::frame_log::FrameLog;
use crate::host::winit::handle::{EventSender, HostHandle};
use crate::host::winit::platform;
use crate::window::window_token::WindowToken;
use glam::UVec2;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use winit::error;
use winit::event_loop::EventLoop;
use winit::window::WindowAttributes;

#[test]
fn run_result_preserves_normal_exit_and_prioritizes_host_failure() {
    let log = FrameLog::default();
    assert!(finish_run(&log, Ok(()), (), Ok(())).is_ok());

    let loop_failure = finish_run(
        &log,
        Ok(()),
        (),
        Err(error::EventLoopError::RecreationAttempt),
    )
    .unwrap_err();
    assert!(matches!(
        loop_failure,
        WinitHostError::RunEventLoop {
            source: error::EventLoopError::RecreationAttempt
        }
    ));

    let host_failure = finish_run(
        &log,
        Err(WinitHostError::Gpu {
            source: GpuRequestError::NoBackend,
        }),
        (),
        Err(error::EventLoopError::RecreationAttempt),
    )
    .unwrap_err();
    assert!(matches!(
        host_failure,
        WinitHostError::Gpu {
            source: GpuRequestError::NoBackend
        }
    ));
}

/// An app dropped at the end of a run reads no window open, though the log still held one as the
/// run ended, so a thread it joins that waits on a window's frames ends at once.
#[test]
fn an_app_drops_after_the_handles_read_no_window() {
    #[derive(Debug)]
    struct ReadsOnDrop {
        handle: HostHandle<()>,
        read: Sender<bool>,
    }
    impl Drop for ReadsOnDrop {
        fn drop(&mut self) {
            self.read.send(self.handle.is_open(WindowToken(1))).unwrap();
        }
    }
    let frame_log = Arc::new(FrameLog::default());
    frame_log.open(WindowToken(1));
    let (events, _loop_end) = mpsc::channel();
    let (read, reads) = mpsc::channel();
    let app = ReadsOnDrop {
        handle: HostHandle {
            sender: EventSender::Channel(events),
            frame_log: Arc::clone(&frame_log),
        },
        read,
    };
    assert!(app.handle.is_open(WindowToken(1)));
    finish_run(&frame_log, Ok(()), app, Ok(())).unwrap();
    assert_eq!(reads.try_recv(), Ok(false));
}

/// A new window's first configure, on a device already lost, builds no swapchain: it counts as
/// unbuilt and the acquire refuses, where wgpu's acquire from that surface panics ("Error in
/// Surface::get_current_texture_view: Validation Error"). On the device before the loss, another
/// window's first configure builds. Contents are held only while the swapchain built stands: a
/// refused configure and a surface let go of leave none, so the window paints whole. Opens native
/// windows, so it runs by hand: `cargo gate-test a_surface_configured_on_a_lost_device --
/// --ignored`.
#[test]
#[ignore = "opens native windows, which a headless machine has none of"]
fn a_surface_configured_on_a_lost_device_refuses_to_acquire() {
    let mut builder = EventLoop::builder();
    platform::test_internals::any_thread(&mut builder);
    let event_loop = builder.build().unwrap();
    let window = || {
        #[expect(
            deprecated,
            reason = "a test has no running loop to make its windows in, and they are all it needs"
        )]
        let window = event_loop.create_window(WindowAttributes::default().with_visible(false));
        Arc::new(window.unwrap())
    };
    let (lost_window, healthy_window) = (window(), window());
    let size = UVec2::splat(64);
    let SurfaceStartup {
        surfaces,
        gpu,
        first_surface: mut lost,
    } = SurfaceManager::start(
        FirstWindow {
            display: event_loop.owned_display_handle(),
            window: &lost_window,
            size,
        },
        HostGpuConfig::default(),
    )
    .unwrap();
    let mut healthy = surfaces.make_surface(&healthy_window, size).unwrap();
    assert_eq!(healthy.prepare(&gpu), TargetContents::Gone);
    assert_eq!(healthy.prepare(&gpu), TargetContents::Held);
    healthy.release();
    assert_eq!(healthy.prepare(&gpu), TargetContents::Gone);

    gpu.lose();
    assert_eq!(lost.prepare(&gpu), TargetContents::Gone);
    assert!(matches!(lost.acquire(), Acquired::Unconfigured));
}
