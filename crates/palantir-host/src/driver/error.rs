//! Why a [`Locator`](crate::Locator) names no one place, and why a [`PlayStep`](crate::PlayStep)
//! could not be played.

use std::error;
use std::fmt::{self, Display, Formatter};
use std::panic::Location;
use std::time::Duration;

use glam::Vec2;

use crate::driver::locator::Found;
use palantir_core::{PointerKind, ScreenshotError};

/// Why a [`Locator`](crate::Locator) found no one place in the last frame. Each case says what
/// corrects the locator, as an agent or a script reads it; an `assert!` instead would end the host
/// on an agent's number. Non-exhaustive, as a locator may learn a new way to miss.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum LocateError {
    /// Nothing matches; `nearest` lists the visible texts that contain the one asked for, or the
    /// first ones when none does.
    NotFound {
        /// The locator, as its `Debug` writes it.
        locator: String,
        /// Texts to try instead.
        nearest: Vec<String>,
    },
    /// Several match and none is picked; `matches` lists each with its index for
    /// [`Locator::nth`](crate::Locator::nth).
    Ambiguous {
        /// The locator, as its `Debug` writes it.
        locator: String,
        /// Each match, in the order [`Locator::nth`](crate::Locator::nth) counts them.
        matches: Vec<Found>,
    },
    /// It matches only what the ancestors' clips hide, so no pointer reaches it.
    OffScreen {
        /// The locator, as its `Debug` writes it.
        locator: String,
    },
    /// Another widget lies on top of it at `point`, where a press would land on that one.
    Covered {
        /// The locator, as its `Debug` writes it.
        locator: String,
        /// Where a press would land on the other widget.
        point: Vec2,
    },
    /// A press would land on a disabled widget, which takes it and does nothing.
    Disabled {
        /// The locator, as its `Debug` writes it.
        locator: String,
    },
    /// [`Locator::nth`](crate::Locator::nth) picks past the matches there are.
    NoNth {
        /// The locator, as its `Debug` writes it.
        locator: String,
        /// The matches the target has.
        count: usize,
    },
    /// The place is at no finite point, which no pointer can go to.
    NotFinite {
        /// The locator, as its `Debug` writes it.
        locator: String,
    },
    /// The app names the place and cannot give it, for a reason of its own
    /// ([`LocateMiss::Refused`](crate::LocateMiss::Refused)).
    Refused {
        /// The locator, as its `Debug` writes it.
        locator: String,
        /// What stands in the way.
        reason: String,
    },
}

impl Display for LocateError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { locator, nearest } if nearest.is_empty() => {
                write!(f, "{locator} matches nothing")
            }
            Self::NotFound { locator, nearest } => write!(
                f,
                "{locator} matches nothing; the nearest are: {}",
                nearest.join(", ")
            ),
            Self::Ambiguous { locator, matches } => {
                write!(
                    f,
                    "{locator} matches {} places; pick one with nth:",
                    matches.len()
                )?;
                for (n, found) in matches.iter().enumerate() {
                    let separator = if n == 0 { " " } else { ", " };
                    write!(
                        f,
                        "{separator}{n}: at ({}, {})",
                        found.point.x, found.point.y
                    )?;
                }
                Ok(())
            }
            Self::OffScreen { locator } => {
                write!(f, "{locator} is clipped out of view; scroll it into view")
            }
            Self::Covered { locator, point } => write!(
                f,
                "{locator} lies under another widget at ({}, {}); close what covers it",
                point.x, point.y
            ),
            Self::Disabled { locator } => {
                write!(f, "{locator} is disabled; a press there does nothing")
            }
            Self::NoNth { locator, count } => {
                write!(f, "{locator} picks past its last match; it has {count}")
            }
            Self::NotFinite { locator } => {
                write!(
                    f,
                    "{locator} is at no finite point; give it finite coordinates"
                )
            }
            Self::Refused { locator, reason } => write!(f, "{locator} has no place: {reason}"),
        }
    }
}

impl error::Error for LocateError {}

/// Why a player could not play a step, settle the window or take its picture. Each case says
/// what corrects the call, as an agent or a script reads it. Non-exhaustive, as a host may learn
/// a new way to fail.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum PlayError {
    /// A locator names no one place.
    Locate(LocateError),
    /// The window still asked for frames when the wait ran out: an animation that never ends, or
    /// an app that asks a repaint every frame. The caller names the failed step, as a [`StepError`]
    /// does by its index.
    Unsettled {
        /// The frames the window recorded while waited on: a harness waits
        /// [`settle_frames`](crate::HarnessBuilder::settle_frames) frames that ask for another, a
        /// remote its real-time wait.
        frames_recorded: u32,
        /// Where the app last asked for the next frame, by
        /// [`Recorder::request_repaint`](palantir_core::widget::Recorder::request_repaint) or a
        /// [`request_repaint_after`](palantir_core::widget::Recorder::request_repaint_after) of
        /// less than a refresh; `None` where something else brought it, as an animation does.
        asked_from: Option<&'static Location<'static>>,
    },
    /// A [`Type`](crate::PlayStep::Type) step's text holds `found`, a control character other than
    /// a newline or a tab, which types no key.
    Untypable {
        /// The character no key types.
        found: char,
    },
    /// A drag that moves `travel` logical pixels, under the threshold a drag starts at, so the
    /// window would read it as a click.
    ShortDrag {
        /// The distance from the press to the release.
        travel: f32,
    },
    /// A [`Scroll`](crate::PlayStep::Scroll) step whose turn is not finite.
    NotFinite,
    /// A picture of a region that holds no pixel of the window.
    EmptyRegion,
    /// A picture of a window that owes as many as it holds at once
    /// ([`ScreenshotError::Full`]).
    ScreenshotsFull,
    /// A picture of a window that paints no pixels: a harness below
    /// [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu).
    NoPixels,
    /// A device asked of a window that paints with none, as losing one is: a harness below
    /// [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu).
    NoDevice,
    /// The device was lost before the window's pixels came back.
    DeviceLost,
    /// The device did not finish the frame whose pixels a player waits for within its bound, and
    /// is not lost: a hang no system has reset yet.
    GpuTimedOut,
    /// The window is not open: it closed, it did not open yet, or its host stopped.
    Disconnected,
    /// Something outside the host holds the window's thread, as a native dialog does until the
    /// person answers it, so no event and no frame runs. See
    /// [`Remote::with_blocked`](crate::Remote::with_blocked).
    Blocked,
    /// The window is hidden or minimized, and its host runs no frames for it until it shows.
    Hidden,
    /// The window gave no answer and ran no frame in `waited` of real time, though it is shown and
    /// its thread reads as free: its thread is busy, or hangs.
    NoFrame {
        /// The time waited.
        waited: Duration,
    },
    /// The app stayed [busy](palantir_core::App::is_busy) and sent no [wake](palantir_core::Waker)
    /// in `waited` of real time: its work hangs, or ends with no wake.
    Busy {
        /// The time waited.
        waited: Duration,
    },
    /// The app stayed [busy](palantir_core::App::is_busy) through `waited` of real time while it
    /// kept waking the window, or on a harness asking for frames, past twenty of the settle's waits
    /// for a wake: its work runs on past one step, which an agent waits for itself. Also a window
    /// that did not settle within the limit of a
    /// [`settle_within`](crate::AgentWindow::settle_within).
    StillBusy {
        /// The time waited.
        waited: Duration,
    },
}

impl Display for PlayError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locate(error) => error.fmt(f),
            Self::Unsettled {
                frames_recorded,
                asked_from: Some(from),
            } => write!(
                f,
                "the window still asks for frames after {frames_recorded} frames; the app last \
                 asked a repaint at {from}"
            ),
            Self::Unsettled {
                frames_recorded,
                asked_from: None,
            } => write!(
                f,
                "the window still asks for frames after {frames_recorded} frames; an animation \
                 runs on, or a wake or a picture is still to come"
            ),
            Self::Untypable { found } => write!(
                f,
                "{found:?} is a control character no key types; type a newline or a tab, or name \
                 the key in a key step"
            ),
            Self::ShortDrag { travel } => write!(
                f,
                "a drag of {travel} px is under the {} px a drag starts at, so it would play as a \
                 click; drag farther",
                PointerKind::Mouse.drag_threshold()
            ),
            Self::NotFinite => {
                f.write_str("the wheel's turn is not finite; scroll by a finite one")
            }
            Self::EmptyRegion => f.write_str("the region holds no pixel of the window"),
            Self::ScreenshotsFull => {
                f.write_str("the window owes as many screenshots as it holds; try a frame later")
            }
            Self::NoPixels => f.write_str("the window paints no pixels; build it with a GPU"),
            Self::NoDevice => f.write_str("the window paints with no device; build it with a GPU"),
            Self::DeviceLost => f.write_str("the device was lost before the pixels came back"),
            Self::GpuTimedOut => {
                f.write_str("the device did not finish the frame in time, and hangs unreset")
            }
            Self::Disconnected => f.write_str("the window is not open"),
            Self::Blocked => f.write_str(
                "something outside the window holds its thread, as a native dialog does; answer \
                 it, then try again",
            ),
            Self::Hidden => {
                f.write_str("the window is hidden or minimized and runs no frame; show it")
            }
            Self::NoFrame { waited } => write!(
                f,
                "the window ran no frame in {} s; its thread is busy, or hangs",
                waited.as_secs_f32()
            ),
            Self::Busy { waited } => write!(
                f,
                "the app stayed busy {} s and sent no wake; its work hangs, or ends with no wake",
                waited.as_secs_f32()
            ),
            Self::StillBusy { waited } => write!(
                f,
                "the window had not settled after {} s; its app is still at work, so wait for it and \
                 settle again",
                waited.as_secs_f32()
            ),
        }
    }
}

impl error::Error for PlayError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            // Skips the locate error itself, whose words the `Display` already forwards.
            Self::Locate(error) => error.source(),
            _ => None,
        }
    }
}

impl From<LocateError> for PlayError {
    fn from(error: LocateError) -> Self {
        Self::Locate(error)
    }
}

impl From<ScreenshotError> for PlayError {
    fn from(error: ScreenshotError) -> Self {
        match error {
            ScreenshotError::EmptyRegion => Self::EmptyRegion,
            ScreenshotError::Full => Self::ScreenshotsFull,
        }
    }
}

/// Why a list of [`PlayStep`](crate::PlayStep)s stopped: the step that failed, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct StepError {
    /// The index of the step that failed, which is also the count of steps played before it.
    pub step: usize,
    /// Why it failed.
    pub source: PlayError,
}

impl Display for StepError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "step {} failed", self.step)
    }
}

impl error::Error for StepError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        Some(&self.source)
    }
}

#[cfg(test)]
mod tests {
    use crate::driver::error::{LocateError, PlayError, StepError};
    use std::error::Error;
    use std::time::Duration;

    /// A failed list names its step and hands on why; a locate failure, which a play error shows
    /// in its own words, is not handed on again.
    #[test]
    fn each_cause_shows_once_in_the_chain() {
        let locate = LocateError::OffScreen {
            locator: "Text(\"Save\")".to_owned(),
        };
        let play = PlayError::Locate(locate.clone());
        assert_eq!(play.to_string(), locate.to_string());
        assert!(play.source().is_none());

        let failed = StepError {
            step: 3,
            source: play.clone(),
        };
        assert_eq!(failed.to_string(), "step 3 failed");
        assert_eq!(
            failed.source().map(ToString::to_string),
            Some(play.to_string())
        );
    }

    #[test]
    fn each_cause_of_no_frame_says_its_own_fix() {
        for (error, text) in [
            (
                PlayError::Blocked,
                "something outside the window holds its thread, as a native dialog does; answer \
                 it, then try again",
            ),
            (
                PlayError::Hidden,
                "the window is hidden or minimized and runs no frame; show it",
            ),
            (
                PlayError::NoFrame {
                    waited: Duration::from_millis(1500),
                },
                "the window ran no frame in 1.5 s; its thread is busy, or hangs",
            ),
        ] {
            assert_eq!(error.to_string(), text);
        }
    }
}
