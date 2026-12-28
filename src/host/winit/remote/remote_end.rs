//! [`RemoteEnd`]: the window side of the remote protocol, which a window of the winit host and a
//! test's loop both drive.

use crate::driver::error::PlayError;
use crate::gpu::device::gpu::Gpu;
use crate::host::winit::frame_summary::FrameSummary;
use crate::host::winit::user_event::{Asked, QueryTask, ShotAsk};
use crate::ui::frame_report::RecordedFrame;
use crate::ui::window_frames::WindowFrames;
use crate::window::screenshot::{Screenshot, ScreenshotId};

/// What one window answers its remotes with: the screenshots they asked that have not landed, one
/// at most for each remote that still waits, and how many sent events it applied, which each
/// frame's summary counts. Each screenshot answers in the frame its image lands in; a window that
/// closes drops the asks, which its remotes read as [`PlayError::Disconnected`]. Refused: the
/// shots in one type and the count and summary in each player of the window, where a test's loop
/// wrote its own copy of the window's side.
#[derive(Debug, Default)]
pub(crate) struct RemoteEnd {
    pending: Vec<PendingShot>,
    /// How many events a remote sent through the handle delivered: inputs, queries, device losses.
    sent_events: u64,
}

#[derive(Debug)]
struct PendingShot {
    id: ScreenshotId,
    asked: Asked<Result<Screenshot, PlayError>>,
}

impl RemoteEnd {
    /// Ask `frames` for the screenshot `ask` names; a refused ask answers at once, and one its
    /// remote gave up on asks nothing.
    pub(crate) fn ask_shot<A: 'static>(&mut self, frames: &mut WindowFrames<A>, ask: ShotAsk) {
        let ShotAsk { region, asked } = ask;
        if asked.is_given_up() {
            return;
        }
        match frames.ask_screenshot(region) {
            Ok(id) => self.pending.push(PendingShot { id, asked }),
            Err(refusal) => asked.answer(|| Err(PlayError::from(refusal))),
        }
    }

    /// Run a query's `task` as an update of `app` between two of `frames`. The query counts as a sent
    /// event, so a remote's settle after it waits for the frame it asks.
    pub(crate) fn run_query<T, A: 'static>(
        &mut self,
        app: &mut T,
        frames: &mut WindowFrames<A>,
        task: QueryTask<T>,
    ) {
        frames.between(|window, commands| task(app, window, commands));
        self.note_sent();
    }

    /// Lose `gpu`, the device the window paints with, unless the remote that asked gave up.
    pub(crate) fn run_lose_device(&mut self, gpu: &Gpu, asked: Asked<()>) {
        asked.answer(|| gpu.lose());
        self.note_sent();
    }

    /// Note that a sent event, an input, a query or a device loss, reached the window.
    pub(crate) const fn note_sent(&mut self) {
        self.sent_events += 1;
    }

    /// Close the frame `frames` just ran, `recorded`: hand each screenshot that landed, or that the
    /// window shrank past, to the remote that asked, and sum the frame up for its remotes.
    pub(crate) fn after_frame<A: 'static>(
        &mut self,
        frames: &WindowFrames<A>,
        recorded: &RecordedFrame,
    ) -> FrameSummary {
        self.pending.retain(|pending| {
            if pending.asked.is_given_up() {
                return false;
            }
            let Some(landed) = frames.screenshot_taken(pending.id) else {
                return true;
            };
            let answer = landed.cloned().map_err(PlayError::from);
            pending.asked.reply.send(answer).ok();
            false
        });
        FrameSummary {
            record_frame_idx: frames.shown().record_frame_idx(),
            sent_events: self.sent_events,
            asked: recorded.asked,
            busy: recorded.busy,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::driver::error::PlayError;
    use crate::gpu::test_gpu::headless_test_gpu;
    use crate::host::harness::Harness;
    use crate::host::harness::harness_builder::HarnessDepth;
    use crate::host::winit::remote::remote_end::RemoteEnd;
    use crate::host::winit::user_event::{Asked, ShotAsk};
    use crate::internals::recorded_app;
    use crate::primitives::geometry::rect::Rect;
    use crate::ui::frame_report::FrameActivity;
    use crate::ui::internals::Ui;
    use glam::UVec2;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;

    /// A shot its remote gave up on asks nothing, and one given up on after it was asked leaves
    /// the window's list at the next frame, so a remote that retries leaves one ask at most.
    #[test]
    fn a_shot_given_up_on_leaves_the_pending_list() {
        let mut h = Harness::mono(UVec2::new(40, 30));
        let mut end = RemoteEnd::default();
        let (reply, answer) = mpsc::sync_channel(1);
        let ask = |given_up: &Arc<AtomicBool>| ShotAsk {
            region: None,
            asked: Asked {
                reply: reply.clone(),
                given_up: Arc::clone(given_up),
            },
        };

        let abandoned = Arc::new(AtomicBool::new(true));
        end.ask_shot(h.frames_mut(), ask(&abandoned));
        assert_eq!(end.pending.len(), 0, "an ask given up on asks nothing");

        let waiting = Arc::new(AtomicBool::new(false));
        end.ask_shot(h.frames_mut(), ask(&waiting));
        let recorded = h.frame_recorded(|_| {});
        let _ = end.after_frame(h.frames(), &recorded);
        assert_eq!(end.pending.len(), 1, "a record-only frame lands no image");

        waiting.store(true, Ordering::Release);
        let _ = end.after_frame(h.frames(), &recorded);
        assert_eq!(end.pending.len(), 0, "given up on after its ask");
        assert!(
            answer.try_recv().is_err(),
            "no answer went to a remote that left"
        );
    }

    /// A shot the window shrank past before it painted is answered with the refusal: (30, 20) + 5 × 5
    /// is inside 40 × 30 and outside 20 × 10.
    #[test]
    fn a_shot_the_window_shrank_past_is_answered() {
        let gpu = headless_test_gpu();
        let mut h = Harness::builder(UVec2::new(40, 30))
            .depth(HarnessDepth::gpu(gpu.handles()))
            .build();
        h.frame(|_| {});
        let mut end = RemoteEnd::default();
        let (reply, answer) = mpsc::sync_channel(1);
        let ask = ShotAsk {
            region: Some(Rect::new(30.0, 20.0, 5.0, 5.0)),
            asked: Asked {
                reply,
                given_up: Arc::default(),
            },
        };
        end.ask_shot(h.frames_mut(), ask);
        h.resize(UVec2::new(20, 10));
        for _ in 0..2 {
            let recorded = h.frame_recorded(|_| {});
            let _ = end.after_frame(h.frames(), &recorded);
        }
        assert_eq!(answer.try_recv(), Ok(Err(PlayError::EmptyRegion)));
        assert_eq!(end.pending.len(), 0);
    }

    /// An app that asks in every frame and changes nothing runs an idle loop, but in the frame a
    /// query brought, which the app did not ask for alone.
    #[test]
    fn a_frame_a_query_brings_is_no_step_of_an_idle_loop() {
        let mut h = Harness::mono(UVec2::new(40, 30));
        let mut end = RemoteEnd::default();
        let mut app = recorded_app(|ui: &mut Ui| ui.request_repaint());
        let mut steps = Vec::new();
        for queried in [false, false, true, false] {
            if queried {
                end.run_query(&mut app, h.frames_mut(), Box::new(|_, _, _| {}));
            }
            let recorded = h.frame_app_recorded(&mut app);
            steps.push(matches!(recorded.activity, FrameActivity::Still(Some(_))));
        }
        assert_eq!(steps, [false, true, false, true]);
    }
}
