//! [`ScreenshotLane`]: a window's screenshots, from the ask to the image.

use crate::display::Display;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::surface::capture::Capture;
use crate::gpu::wgpu_backend::WgpuBackend;
use crate::gpu::wgpu_backend::render_stream::RenderStream;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::urect::URect;
use crate::primitives::math::domain::vec2;
use crate::window::error::ScreenshotError;
use crate::window::screenshot::{
    MAX_PENDING_SCREENSHOTS, Screenshot, ScreenshotId, ScreenshotRequest,
};
use glam::{UVec2, Vec2};
use std::collections::VecDeque;

/// The physical pixels of a logical `region` of `display`: edges rounded out, so every pixel
/// the region touches is in, and held inside the surface.
#[expect(
    clippy::cast_sign_loss,
    reason = "each coordinate is floored at zero first, and `as` saturates the far side"
)]
fn physical_region(region: Rect, display: Display) -> URect {
    let scale = display.scale_factor();
    let max = region.max();
    let bound = display.physical;
    let corner = |x: f32, y: f32| {
        UVec2::new(
            (x.max(0.0) as u32).min(bound.x),
            (y.max(0.0) as u32).min(bound.y),
        )
    };
    let min = corner(
        (region.min.x * scale).floor(),
        (region.min.y * scale).floor(),
    );
    let max = corner((max.x * scale).ceil(), (max.y * scale).ceil());
    URect::from_min_max(min, max.max(min))
}

/// An answer on its way.
#[derive(Debug)]
pub(super) enum PendingScreenshot {
    /// A [`Capture`] with the request it answers, and the logical region and scale it was taken at.
    Copying {
        capture: Capture,
        request: ScreenshotRequest,
        region: Rect,
        scale: f32,
    },
    /// The window that painted it had shrunk past the request's region:
    /// [`ScreenshotError::EmptyRegion`], in its turn.
    Refused(ScreenshotRequest),
}

impl PendingScreenshot {
    const fn request(&self) -> ScreenshotRequest {
        match *self {
            Self::Copying { request, .. } | Self::Refused(request) => request,
        }
    }

    /// Whether the device still has to finish it.
    fn is_copying(&self) -> bool {
        match self {
            Self::Copying { capture, .. } => capture.is_pending(),
            Self::Refused(_) => false,
        }
    }
}

/// What came back for one ask.
#[derive(Debug)]
pub(crate) enum LandedScreenshot {
    Taken(Screenshot),
    Refused(ScreenshotId),
}

impl LandedScreenshot {
    pub(crate) const fn id(&self) -> ScreenshotId {
        match self {
            Self::Taken(image) => image.id(),
            Self::Refused(id) => *id,
        }
    }

    /// # Errors
    ///
    /// [`ScreenshotError::EmptyRegion`] for a refused one.
    pub(crate) const fn image(&self) -> Result<&Screenshot, ScreenshotError> {
        match self {
            Self::Taken(image) => Ok(image),
            Self::Refused(_) => Err(ScreenshotError::EmptyRegion),
        }
    }
}

/// Every image a window owes the app, at most [`MAX_PENDING_SCREENSHOTS`]: asked and not yet
/// painted, or on its way back from the device. The app asks it directly or by command and the
/// frame's GPU half answers it, so no count has to say in one place what the other holds.
#[derive(Debug, Default)]
pub(crate) struct ScreenshotLane {
    /// The images asked for, one per distinct region, until a frame paints them. Each resolves
    /// against the display of that frame, so one asked before a resize, or before a frame the host
    /// did not present (an outdated swapchain), takes the window as it is then.
    pub(super) asks: Vec<ScreenshotRequest>,
    /// Answers on their way, oldest first; one lands per frame.
    pub(super) pending: VecDeque<PendingScreenshot>,
    /// What came back for the running frame, until the next one that paints. Boxed: rare and cold.
    landed: Option<Box<LandedScreenshot>>,
    /// The id the next ask takes; `None` before the first.
    next: Option<ScreenshotId>,
}

impl ScreenshotLane {
    /// Ask for an image of the logical `region` of `window`, all of it for `None`, from the next
    /// frame that paints. Before a first frame `window` is empty, and no region is outside it yet. A
    /// region equal to one no frame painted yet, as a replayed record pass asks, takes that one's id.
    ///
    /// # Errors
    ///
    /// [`ScreenshotError::EmptyRegion`] for a region with no pixel of `window`, and
    /// [`ScreenshotError::Full`] for an ask past [`MAX_PENDING_SCREENSHOTS`].
    #[track_caller]
    pub(crate) fn ask(
        &mut self,
        region: Option<Rect>,
        window: Rect,
    ) -> Result<ScreenshotId, ScreenshotError> {
        if let Some(region) = region {
            vec2::offset(region.min);
            vec2::offset(Vec2::new(region.size.w, region.size.h));
            let holds_none = if window.is_paint_empty() {
                region.is_paint_empty()
            } else {
                region.clamp_to(window).is_paint_empty()
            };
            if holds_none {
                return Err(ScreenshotError::EmptyRegion);
            }
        }
        if let Some(asked) = self.asks.iter().find(|asked| asked.region == region) {
            return Ok(asked.id);
        }
        if self.asks.len() + self.pending.len() >= MAX_PENDING_SCREENSHOTS {
            return Err(ScreenshotError::Full);
        }
        let id = self.next.unwrap_or(ScreenshotId::FIRST);
        self.next = Some(id.next());
        self.asks.push(ScreenshotRequest { region, id });
        Ok(id)
    }

    /// Whether the image of the ask `id` is still to come.
    pub(crate) fn owes(&self, id: ScreenshotId) -> bool {
        self.asks.iter().any(|asked| asked.id == id)
            || self
                .pending
                .iter()
                .any(|pending| pending.request().id == id)
    }

    /// Drop every ask no frame painted, for a host that paints none.
    pub(super) fn drop_asks(&mut self) {
        self.asks.clear();
    }

    /// Whether the frame about to paint takes a screenshot.
    pub(super) const fn is_capturing(&self) -> bool {
        !self.asks.is_empty()
    }

    /// Whether a screenshot is on its way back from the device, which a later frame lands.
    pub(super) const fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Whether the device's copy of every screenshot owed has landed, or failed, so the next frame
    /// hands the oldest over.
    pub(super) fn all_landed(&self) -> bool {
        !self.pending.iter().any(PendingScreenshot::is_copying)
    }

    /// Whether the window owes a frame for a screenshot, as nothing else wakes the host when one
    /// lands.
    pub(super) const fn owes_frame(&self) -> bool {
        self.is_capturing() || self.has_pending()
    }

    /// What the window kept on an earlier device is gone with it: each answer on its way goes back to
    /// the asks, ahead of the asks queued since.
    pub(super) fn requeue_pending(&mut self) {
        self.asks.splice(
            0..0,
            self.pending.drain(..).map(|pending| pending.request()),
        );
    }

    /// What came back for the running frame.
    pub(crate) fn landed(&self) -> Option<&LandedScreenshot> {
        self.landed.as_deref()
    }

    /// Land the oldest answer that has come back for the frame about to run, or none. A copy the
    /// device failed, as only a lost one does, goes back to the asks, and the next frame that paints
    /// takes it again; a copy a lost device never finishes goes back when a new device attaches.
    pub(super) fn land(&mut self, gpu: &Gpu) {
        self.landed = None;
        if !self.pending.is_empty() {
            // The map callbacks of the copies the device finished, without waiting for the rest.
            gpu.poll();
        }
        // Each failed ask is older than the asks queued since, so it goes ahead of them, in order.
        let mut requeued = 0;
        while let Some(answer) = self.pending.pop_front_if(|answer| !answer.is_copying()) {
            let landed = match answer {
                PendingScreenshot::Refused(request) => LandedScreenshot::Refused(request.id),
                PendingScreenshot::Copying {
                    capture,
                    request,
                    region,
                    scale,
                } => {
                    let Some(image) = capture.take() else {
                        self.asks.insert(requeued, request);
                        requeued += 1;
                        continue;
                    };
                    LandedScreenshot::Taken(Screenshot::new(image, scale, region, request.id))
                }
            };
            self.landed = Some(Box::new(landed));
            return;
        }
    }

    /// Copy each image asked for out of the frame `stream` just painted on `display`.
    pub(super) fn capture_all(
        &mut self,
        backend: &mut WgpuBackend,
        stream: &RenderStream,
        display: Display,
    ) {
        let window = display.logical_rect();
        for request in self.asks.drain(..) {
            let region = request
                .region
                .map_or(window, |region| region.clamp_to(window));
            // The window shrank past the region, or never held it: there is no pixel to copy.
            self.pending.push_back(if region.is_paint_empty() {
                PendingScreenshot::Refused(request)
            } else {
                PendingScreenshot::Copying {
                    capture: backend.capture(stream, physical_region(region, display)),
                    request,
                    region,
                    scale: display.scale_factor(),
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::surface::capture::Capture;
    use crate::gpu::test_gpu::headless_test_gpu;
    use crate::primitives::geometry::rect::Rect;
    use crate::ui::window_frames::screenshot_lane::{PendingScreenshot, ScreenshotLane};
    use crate::window::screenshot::{ScreenshotId, ScreenshotRequest};

    fn request(id: ScreenshotId) -> ScreenshotRequest {
        ScreenshotRequest { region: None, id }
    }

    /// An ask owes a frame until a frame paints it, and a copy until it lands: each alone does. A
    /// loss sends each copy back ahead of the asks queued since, oldest first: copies 1 and 2 of
    /// asks 1, 2 and 3 leave the asks in that order, with nothing left on the device.
    #[test]
    fn a_screenshot_owes_a_frame_and_a_loss_requeues_it_first() {
        let gpu = headless_test_gpu();
        let pending = |id| PendingScreenshot::Copying {
            capture: Capture::never_landing(&gpu),
            request: request(id),
            region: Rect::new(0.0, 0.0, 1.0, 1.0),
            scale: 1.0,
        };
        let first = ScreenshotId::FIRST;
        let second = first.next();
        let third = second.next();

        let mut lane = ScreenshotLane::default();
        assert!(!lane.owes_frame());
        assert!(lane.all_landed(), "no copy is owed");

        lane.asks.push(request(third));
        assert!(lane.is_capturing());
        assert!(!lane.has_pending());
        assert!(lane.owes_frame());
        assert!(lane.all_landed());

        lane.pending.push_back(pending(first));
        lane.pending.push_back(pending(second));
        assert!(lane.has_pending());
        assert!(!lane.all_landed());
        lane.asks.clear();
        assert!(!lane.is_capturing());
        assert!(lane.owes_frame());

        lane.asks.push(request(third));
        lane.requeue_pending();
        assert_eq!(lane.asks, [request(first), request(second), request(third)]);
        assert!(!lane.has_pending());
    }
}
