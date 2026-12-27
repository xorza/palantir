//! [`HarnessSession`]: a [`Harness`] and its app, driven as an [`AgentWindow`].

use std::time::Duration;

use glam::Vec2;

use crate::driver::agent_window::AgentWindow;
use crate::driver::error::{PlayError, StepError};
use crate::driver::locator::{Locate, Locator, Reach};
use crate::driver::play::{self, Stage};
use crate::driver::play_step::PlayStep;
use crate::host::harness::{Harness, device_answered};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::input::input_event::InputEvent;
use crate::ui::app::App;
use crate::ui::commands::UiCommands;
use crate::ui::shown_frame::ShownFrame;
use crate::ui::window::Window;
use crate::window::screenshot::Screenshot;

/// A [`Harness`] with the app it runs, from [`Harness::session`]: the [`AgentWindow`] verbs, as a
/// [`Remote`](crate::Remote) offers them on a live window. Borrowed for as long as the steps take,
/// as the harness owns no app.
#[derive(Debug)]
pub struct HarnessSession<'h, T: App> {
    pub(super) harness: &'h mut Harness<T::Action>,
    pub(super) app: &'h mut T,
}

impl<T: App> AgentWindow<T> for HarnessSession<'_, T> {
    /// Play `steps` on the app in order, as a person at the window would, settling after each;
    /// the first that fails stops the rest. The frames held input owes run first. Every locator of
    /// a step resolves before its input goes in, and a button or a modifier it holds is always
    /// released, so a failed step leaves nothing held. Separate presses wait out the double-click
    /// interval, and a press moves the pointer first and settles, so it lands on what the pointer
    /// hovers. Returns the frames recorded.
    ///
    /// # Errors
    ///
    /// [`StepError`], naming the step it stopped at.
    fn play<X: Locate<T>>(&mut self, steps: &[PlayStep<X>]) -> Result<u32, StepError> {
        let first = self.harness.window().record_frame_idx();
        self.harness.windows.begin();
        // A locator reads the last frame, and a step's own input needs the room.
        self.harness.deliver_held_input(self.app);
        play::play_all(self, steps)?;
        Ok(play::frames_recorded(
            first,
            self.harness.window().record_frame_idx(),
        ))
    }

    /// Run frames of the app, the clock moving one frame's time before each, until one asks no
    /// repaint, no screenshot is on its way back from the device, which it waits for, no
    /// [wake](crate::Waker) waits, and the app is not [busy](App::is_busy). While the app is busy
    /// and asks nothing, the settle waits in real time for each wake its work sends, as long as
    /// the work goes on. A caret blink asks a timed wake, not a repaint, so it settles. Returns
    /// the frames recorded.
    ///
    /// # Errors
    ///
    /// [`PlayError::Unsettled`] when the window still asks after the builder's
    /// [`settle_frames`](crate::HarnessBuilder::settle_frames) frames that ask and no work brings,
    /// [`PlayError::Busy`] when a busy app sends no wake in its
    /// [`background_wait`](crate::HarnessBuilder::background_wait), [`PlayError::StillBusy`] when
    /// it is still at work past twenty of those waits, [`PlayError::DeviceLost`] when the
    /// window asks for frames or screenshots of a lost device, and [`PlayError::GpuTimedOut`] when
    /// the device does not finish the copy of a screenshot it asks for.
    fn settle(&mut self) -> Result<u32, PlayError> {
        self.settle_within(Duration::MAX)
    }

    fn settle_within(&mut self, limit: Duration) -> Result<u32, PlayError> {
        self.harness.windows.begin();
        self.harness.settle_frames_of(self.app, limit)
    }

    /// A picture of `region`, the whole window for none, as the frame after those held input owes
    /// paints it, taken as the app's own
    /// [`Commands::screenshot`](crate::Commands::screenshot) takes it.
    ///
    /// # Errors
    ///
    /// [`PlayError::NoPixels`] below [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu),
    /// [`PlayError::EmptyRegion`] for a region outside the window, [`PlayError::ScreenshotsFull`]
    /// while the window owes as many as it holds, [`PlayError::DeviceLost`] when
    /// the device is lost, [`PlayError::GpuTimedOut`] when it does not finish the frame in time,
    /// and [`PlayError::Unsettled`] when the picture has not landed after the builder's
    /// [`settle_frames`](crate::HarnessBuilder::settle_frames).
    fn shot(&mut self, region: Option<Rect>) -> Result<Screenshot, PlayError> {
        let h = &mut *self.harness;
        if !h.paint.paints() {
            return Err(PlayError::NoPixels);
        }
        // Nothing would paint the ask, and one left behind counts against the next shots.
        if h.is_device_lost() {
            return Err(PlayError::DeviceLost);
        }
        // Before the ask, as a picture stays for one frame and `next_frame` runs one for each held
        // event.
        h.windows.begin();
        h.deliver_held_input(self.app);
        let asked = h.window.frames.ask_screenshot(region)?;
        // The frame paints the image; once the device's copy is back, the next frame lands it,
        // after any image an earlier ask is owed, one a frame.
        let first = h.window().record_frame_idx();
        h.next_frame(self.app);
        for _ in 0..h.pace.settle_frames.get() {
            device_answered(h.wait_for_gpu())?;
            h.next_frame(self.app);
            if let Some(landed) = h.window.frames.screenshot_taken(asked) {
                return Ok(landed?.clone());
            }
        }
        // The last frame's submit can find the loss.
        if h.is_device_lost() {
            return Err(PlayError::DeviceLost);
        }
        Err(PlayError::Unsettled {
            frames_recorded: play::frames_recorded(first, h.window().record_frame_idx()),
            // The picture kept the frames coming, whatever the app asked beside it.
            asked_from: None,
        })
    }

    /// `f` on the app and the last frame, at once: no frame runs and the clock holds still.
    fn read<R: Send + 'static>(
        &mut self,
        f: impl FnOnce(&T, ShownFrame<'_>) -> R + Send + 'static,
    ) -> Result<R, PlayError> {
        Ok(f(self.app, self.harness.shown()))
    }

    /// `f` on the app and the last frame, at once, and the next frame records, as `f` may have
    /// changed the app.
    fn query<R: Send + 'static>(
        &mut self,
        f: impl FnOnce(&mut T, &Window, &mut UiCommands) -> R + Send + 'static,
    ) -> Result<R, PlayError> {
        let frames = &mut self.harness.window.frames;
        Ok(frames.between(|window, commands| f(self.app, window, commands)))
    }

    /// Lose the harness's device at once. The frames after it run the app and paint nothing until
    /// [`Harness::recover`].
    ///
    /// # Errors
    ///
    /// [`PlayError::NoDevice`] below [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu).
    fn lose_device(&mut self) -> Result<(), PlayError> {
        self.harness.gpu().ok_or(PlayError::NoDevice)?.lose();
        Ok(())
    }
}

/// The session on the harness's stepped clock, as the shared rules play it.
impl<T: App, X: Locate<T>> Stage<X> for HarnessSession<'_, T> {
    fn point(&mut self, at: &Locator<X>, reach: Reach) -> Result<Vec2, PlayError> {
        Ok(at.point_for(self.app, self.harness.shown(), reach)?)
    }

    fn input(&mut self, event: InputEvent<'_>) {
        self.harness.on_input(event);
    }

    fn frame(&mut self) -> Result<(), PlayError> {
        self.harness.next_frame(self.app);
        Ok(())
    }

    fn settle(&mut self) -> Result<(), PlayError> {
        self.harness
            .settle_frames_of(self.app, Duration::MAX)
            .map(drop)
    }

    fn wait(&mut self, dt: Duration) -> Result<(), PlayError> {
        let end = self.harness.time + dt;
        while self.harness.time < end {
            self.harness.next_frame(self.app);
        }
        Ok(())
    }

    fn space_press(&mut self) -> Result<(), PlayError> {
        self.harness.pass_click_run(self.app);
        Ok(())
    }

    /// The harness's input door notes each press, at the time its queue stamps it with.
    fn note_press(&mut self) {}
}
