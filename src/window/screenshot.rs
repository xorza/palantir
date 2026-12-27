//! [`Screenshot`]: an image of a frame, as [`Window::screenshot_taken`](crate::Window::screenshot_taken)
//! hands it over, and the [`ScreenshotId`] that names the ask it answers.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::paint::image::Image;
use glam::UVec2;

/// The window or a region of it as the frame painted it, asked for with
/// [`Recorder::request_screenshot`](crate::widget::Recorder::request_screenshot).
#[derive(Clone, Debug, PartialEq)]
pub struct Screenshot {
    image: Image,
    scale: f32,
    region: Rect,
    id: ScreenshotId,
}

/// Names one [`Recorder::request_screenshot`](crate::widget::Recorder::request_screenshot), so two asks in one window
/// cannot take each other's image through [`Window::screenshot_taken`](crate::Window::screenshot_taken).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScreenshotId(u64);

/// How many screenshots a window owes at once, asked and not painted or on their way back from
/// the device. Each holds up to a whole window's pixels, 31.6 MiB at 4K, so the count is bounded;
/// eight leave room for a burst of regions in one frame over the frames a readback takes.
pub(crate) const MAX_PENDING_SCREENSHOTS: usize = 8;

/// One ask, as the app made it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScreenshotRequest {
    /// Logical, not clamped; `None` is the whole window of the frame that paints it.
    pub(crate) region: Option<Rect>,
    pub(crate) id: ScreenshotId,
}

impl ScreenshotId {
    pub(crate) const FIRST: Self = Self(1);

    pub(crate) const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

impl Screenshot {
    pub(crate) const fn new(image: Image, scale: f32, region: Rect, id: ScreenshotId) -> Self {
        Self {
            image,
            scale,
            region,
            id,
        }
    }

    pub(crate) const fn id(&self) -> ScreenshotId {
        self.id
    }

    /// One texel per physical pixel.
    pub const fn image(&self) -> &Image {
        &self.image
    }

    /// Physical pixels per logical pixel when the frame was painted.
    pub const fn scale_factor(&self) -> f32 {
        self.scale
    }

    /// The logical rect the image covers, clamped to the window. Scaled, its edges round out to
    /// the image's whole physical pixels.
    pub const fn region(&self) -> Rect {
        self.region
    }

    /// The part of the logical `rect` shown by a `picture`-texel-sized picture of this image
    /// (scaled as [`Image::fitted`] does), in the picture's texels; `None` when none of it shows.
    pub fn place(&self, rect: Rect, picture: UVec2) -> Option<Rect> {
        let origin = (self.region.min * self.scale).floor();
        let factor = picture.as_vec2() / self.image.size().as_vec2();
        let min = (rect.min * self.scale - origin) * factor;
        let max = (rect.max() * self.scale - origin) * factor;
        let bounds = Rect::new(0.0, 0.0, picture.x as f32, picture.y as f32);
        Rect::from_min_max(min, max).intersect(bounds)
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::paint::image::Image;
    use crate::window::screenshot::{Screenshot, ScreenshotId};
    use glam::UVec2;

    /// A 2× screenshot of the logical region at (10, 20), 20 × 10, is 40 × 20 texels from the
    /// physical origin (20, 40). Fitted to half, 20 × 10: the logical rect (14, 24, 8, 8) is
    /// physical (28, 48)–(44, 64), so (8, 8)–(24, 24) from the origin, (4, 4)–(12, 12) halved, and
    /// the picture's 10 rows cut it to (4, 4, 8, 6). A rect outside the region shows nowhere.
    #[test]
    fn a_rect_lands_in_the_fitted_picture() {
        let shot = Screenshot::new(
            Image::blank(UVec2::new(40, 20)),
            2.0,
            Rect::new(10.0, 20.0, 20.0, 10.0),
            ScreenshotId::FIRST,
        );
        let picture = UVec2::new(20, 10);
        assert_eq!(
            shot.place(Rect::new(14.0, 24.0, 8.0, 8.0), picture),
            Some(Rect::new(4.0, 4.0, 8.0, 6.0))
        );
        assert_eq!(shot.place(Rect::new(0.0, 0.0, 5.0, 5.0), picture), None);
    }
}
