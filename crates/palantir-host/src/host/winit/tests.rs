use std::convert::Infallible;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};

use glam::UVec2;
use winit::error;
use winit::event_loop::EventLoop;
use winit::window::WindowAttributes;

use crate::host::harness::recorded::Recorded;
use crate::host::winit::config::WinitHostConfig;
use crate::host::winit::error::WinitHostError;
use crate::host::winit::frame_log::FrameLog;
use crate::host::winit::handle::{EventSender, HostHandle};
use crate::host::winit::quit_answer::{QuitAnswer, QuitReply};
use crate::host::winit::system_report::WatchEvent;
use crate::host::winit::user_event::UserEvent;
use crate::host::winit::wake_latch::WakeLatch;
use crate::host::winit::{AppFactory, Bootstrap, HostPhase, finish_run, platform};
use palantir_core::parts::{UiResources, assets};
use palantir_core::{Ui, WindowToken};
use palantir_render::GpuRequestError;
use palantir_render::parts::{
    Acquired, FirstWindow, HostGpuConfig, SurfaceManager, SurfaceStartup, TargetContents,
};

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

/// A host with no window yet keeps the tasks for its app, in order, and ends at a quit, which answers
/// the system's request for one. A wake it drops lowers its latch, so the next one sends again. One
/// that ended keeps its result and still lowers the latch.
#[test]
fn a_host_with_no_window_keeps_tasks_and_ends_at_a_quit() {
    type Still = Recorded<fn(&mut Ui<Infallible>), Infallible>;
    let bootstrap = || {
        HostPhase::<Still>::Bootstrap(Bootstrap {
            token: WindowToken(1),
            config: WinitHostConfig::default(),
            create_app: None,
            pending_tasks: Vec::new(),
        })
    };
    let lowers_latch = |phase: &mut HostPhase<Still>| {
        let latch = WakeLatch::default();
        assert!(latch.raise());
        phase.on_user_event(UserEvent::Repaint(WindowToken(1), latch.clone()));
        latch.raise()
    };

    let mut phase = bootstrap();
    let (ran, order) = mpsc::channel();
    for n in [1, 2] {
        let ran = ran.clone();
        phase.on_user_event(UserEvent::RunOnMain(Box::new(move |_| {
            ran.send(n).unwrap();
        })));
    }
    phase.on_user_event(UserEvent::Watch(WatchEvent::LowMemory));
    assert!(lowers_latch(&mut phase));
    let HostPhase::Bootstrap(kept) = &mut phase else {
        panic!("no window opened, and none was asked to close: {phase:?}");
    };
    let mut made = |create: AppFactory<Still>| {
        kept.create_app = Some(create);
        let (events, _) = mpsc::channel();
        let handle = HostHandle {
            sender: EventSender::Channel(events),
            frame_log: Arc::default(),
        };
        kept.create_app(assets::new(UiResources::isolated_mono()), handle)
    };
    let failed = made(Box::new(|_, _| Err("no settings".into())))
        .err()
        .unwrap();
    assert!(
        matches!(&failed, WinitHostError::CreateApp { source } if source.to_string() == "no settings")
    );
    assert_eq!(order.try_iter().count(), 0, "no app, so no task ran");
    made(Box::new(|_, _| Ok(Still::new(|_| {}, Vec::new())))).unwrap();
    assert_eq!(order.try_iter().collect::<Vec<_>>(), [1, 2]);

    phase.on_user_event(UserEvent::Quit);
    assert!(matches!(phase, HostPhase::Ended { result: Ok(()), .. }));

    let mut phase = bootstrap();
    let (answer, answers) = mpsc::channel();
    phase.on_user_event(UserEvent::Watch(WatchEvent::QuitAsked(QuitReply::new(
        move |given| answer.send(given).unwrap(),
    ))));
    assert_eq!(answers.try_recv(), Ok(QuitAnswer::Quits));
    assert!(matches!(phase, HostPhase::Ended { result: Ok(()), .. }));

    phase.fail(WinitHostError::DeviceKeptLost);
    phase.on_user_event(UserEvent::Quit);
    assert!(lowers_latch(&mut phase));
    assert!(matches!(
        phase,
        HostPhase::Ended {
            result: Err(WinitHostError::DeviceKeptLost),
            ..
        }
    ));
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
