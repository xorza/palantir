//! This suite's golden directory, bound once so a fixture names only its image.

#![expect(
    clippy::cast_sign_loss,
    reason = "test fixtures cast non-negative sizes, coordinates, indices and color channels"
)]

use palantir::glam::UVec2;
use palantir::golden::{Goldens, Tolerance};
use palantir::internals::headless_test_adapter;
use palantir::{Image, Rect};
use std::sync::OnceLock;

/// The suite's directory: goldens under `golden/`, failures under `output/`.
pub(crate) const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/visual");

/// The suite's goldens, held to `Tolerance::EXACT` and each to the adapter that wrote it. They are
/// local, so an unchanged tree diffs at zero and another adapter fails with that reason instead of
/// suite-wide pixel diffs. Built once, as naming the adapter leases the GPU.
pub(crate) fn suite() -> &'static Goldens {
    static SUITE: OnceLock<Goldens> = OnceLock::new();
    SUITE.get_or_init(|| Goldens::new(ROOT).with_adapter(headless_test_adapter()))
}

/// `actual` and `expected` agree in every pixel; `name` is a file name, not a sentence.
#[track_caller]
pub(crate) fn assert_same(name: &str, actual: &Image, expected: &Image) {
    suite().assert_same(name, actual, expected);
}

/// [`assert_same`], with every channel of every pixel within `levels` 8-bit steps.
#[track_caller]
pub(crate) fn assert_within(name: &str, actual: &Image, expected: &Image, levels: u8) {
    let tolerance = Tolerance {
        max_delta: levels,
        max_pixels: u32::MAX,
    };
    suite()
        .clone()
        .with_tolerance(tolerance)
        .assert_same(name, actual, expected);
}

/// The pixels of `image` inside `region`, whose edges must be whole pixels.
pub(crate) fn crop(image: &Image, region: Rect) -> Image {
    image.cropped(
        UVec2::new(region.min.x as u32, region.min.y as u32),
        UVec2::new(region.size.w as u32, region.size.h as u32),
    )
}
