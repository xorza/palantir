//! [`AgentWindow`]: the verbs an agent drives a window with, on either host.

use std::time::Duration;

use crate::driver::error::{PlayError, StepError};
use crate::driver::locator::{Found, Locate, Locator};
use crate::driver::play_step::PlayStep;
use crate::primitives::geometry::rect::Rect;
use crate::ui::commands::UiCommands;
use crate::ui::inspected_widget::InspectedWidget;
use crate::ui::shown_frame::ShownFrame;
use crate::ui::window::Window;
use crate::window::screenshot::Screenshot;

/// What [`AgentWindow::read`] runs: a name for each closure that reads the app `A` and the last
/// frame, sent to the window's thread. Nothing implements it by hand.
pub trait AppRead<A, R>: FnOnce(&A, ShownFrame<'_>) -> R + Send + 'static {}

impl<A, R, F> AppRead<A, R> for F where F: FnOnce(&A, ShownFrame<'_>) -> R + Send + 'static {}

/// What [`AgentWindow::query`] runs: [`AppRead`] for a closure that writes the app and commands its
/// window.
pub trait AppQuery<A, R>: FnOnce(&mut A, &Window, &mut UiCommands) -> R + Send + 'static {}

impl<A, R, F> AppQuery<A, R> for F where
    F: FnOnce(&mut A, &Window, &mut UiCommands) -> R + Send + 'static
{
}

/// A window of the app `A` an agent drives as a person at it would: a [`Remote`](crate::Remote) on
/// a live window, or a [`HarnessSession`](crate::HarnessSession) on a [`Harness`](crate::Harness)
/// and its app. One set of verbs, so a driver writes each step once for both hosts. They differ
/// only in who holds the app: a harness takes it for each session, and a remote's lives on the
/// window's thread. Refused: matching inherent methods on each host, which a driver still joined
/// through an enum of its own.
pub trait AgentWindow<A> {
    /// Play `steps` in order, settling after each; the first that fails stops the rest. Returns
    /// the frames recorded: a frame that only paints, as a caret's blink does, does not count.
    ///
    /// # Errors
    ///
    /// [`StepError`], naming the step it stopped at.
    fn play<X: Locate<A>>(&mut self, steps: &[PlayStep<X>]) -> Result<u32, StepError>;

    /// Run the window until a frame asks no repaint and the app is not [busy](crate::App::is_busy);
    /// returns the frames recorded, as [`Self::play`] counts them.
    ///
    /// # Errors
    ///
    /// The [`PlayError`] that kept it from settling.
    fn settle(&mut self) -> Result<u32, PlayError>;

    /// [`Self::settle`] for at most `limit` of real time, for a caller that has to look up while
    /// the app works: past it the window goes on, and a later settle goes on from there.
    /// It runs a frame at least where the caller runs the frames.
    ///
    /// # Errors
    ///
    /// [`PlayError::StillBusy`] at `limit`, whatever the window still waits for, and what
    /// [`Self::settle`] fails with before it.
    fn settle_within(&mut self, limit: Duration) -> Result<u32, PlayError>;

    /// A picture of `region`, the whole window for none, as a later frame paints it.
    ///
    /// # Errors
    ///
    /// The [`PlayError`] that kept the picture from landing.
    fn shot(&mut self, region: Option<Rect>) -> Result<Screenshot, PlayError>;

    /// What `f` returns, run with the app and the last frame. It asks no frame
    /// and counts as no event, so the next settle waits for nothing on its account, and a hidden
    /// window answers it. To change the app, [`Self::query`].
    ///
    /// # Errors
    ///
    /// The [`PlayError`] that kept the window from answering.
    fn read<R: Send + 'static>(&mut self, f: impl AppRead<A, R>) -> Result<R, PlayError>;

    /// What `f` returns, run between two frames as an [`App::update`](crate::App::update) runs ahead
    /// of one: it writes the app, reads the window as the last frame left it, and its commands are
    /// carried out as it returns. The next frame records, which the next settle waits for, so a read
    /// after it sees what `f` changed.
    ///
    /// # Errors
    ///
    /// The [`PlayError`] that kept the window from answering.
    fn query<R: Send + 'static>(&mut self, f: impl AppQuery<A, R>) -> Result<R, PlayError>;

    /// Lose the graphics device the window paints with, as a GPU hang does, through
    /// [`Gpu::lose`](crate::Gpu::lose): every window on the device loses it. A
    /// [`WinitHost`](crate::WinitHost) opens a new one before the window's next frame, which the
    /// next [settle](Self::settle) waits for, and at the fourth loss within a minute ends with
    /// [`DeviceKeptLost`](crate::WinitHostError::DeviceKeptLost); a [`Harness`](crate::Harness)
    /// paints nothing until its owner hands it one through
    /// [`Harness::recover`](crate::Harness::recover).
    ///
    /// # Errors
    ///
    /// [`PlayError::NoDevice`] for a window that paints with no device, and what
    /// [`Self::query`] fails with.
    fn lose_device(&mut self) -> Result<(), PlayError>;

    /// The one place `at` names in the last frame, through [`Self::read`].
    ///
    /// # Errors
    ///
    /// [`PlayError::Locate`] when `at` names no one place, and what [`Self::read`] fails with.
    fn find<X: Locate<A>>(&mut self, at: &Locator<X>) -> Result<Found, PlayError> {
        let at = at.clone();
        Ok(self.read(move |app, ui| at.find(app, ui))??)
    }

    /// The visible interactive widgets of the last frame whose text holds `filter`, ignoring
    /// case, in paint order, through [`Self::read`]: what an agent reads to pick a locator.
    ///
    /// # Errors
    ///
    /// What [`Self::read`] fails with.
    fn widgets(&mut self, filter: Option<&str>) -> Result<Vec<InspectedWidget>, PlayError> {
        let filter = filter.map(str::to_owned);
        self.read(move |_, ui| InspectedWidget::visible(ui, filter.as_deref()))
    }
}
