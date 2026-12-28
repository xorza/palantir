//! Pixel-diff coverage: what counts as differing, what decides the verdict, and the golden
//! directory's bookkeeping.

use std::path::PathBuf;

use crate::golden::{Goldens, OnMismatch, Tolerance, load};
use crate::internals::panic_probe;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::paint::image::Image;
use glam::UVec2;
use std::env;
use std::fs;
use std::process;

fn solid(w: u32, h: u32, texel: SrgbaU8) -> Image {
    let mut image = Image::blank(UVec2::new(w, h));
    image.texels_mut().fill(texel);
    image
}

fn with_texel(mut image: Image, x: u32, y: u32, texel: SrgbaU8) -> Image {
    image.row_mut(y)[x as usize] = texel;
    image
}

#[test]
fn identical_images_pass_exactly() {
    let image = solid(8, 8, SrgbaU8::rgb(10, 20, 30));
    let report = Tolerance::EXACT.diff(&image, &image);
    assert_eq!(report.max_channel_delta, 0);
    assert_eq!(report.differing_pixels, 0);
    assert!(report.passes());
    assert_eq!(Tolerance::default(), Tolerance::EXACT);
}

/// A pixel differs on any channel difference; the verdict bounds the differing count and the worst
/// delta.
#[test]
fn the_verdict_bounds_both_the_count_and_the_delta() {
    let e = solid(10, 10, SrgbaU8::rgb(100, 100, 100));
    let a = with_texel(e.clone(), 3, 4, SrgbaU8::rgb(103, 100, 100));

    let exact = Tolerance::EXACT.diff(&a, &e);
    assert_eq!(exact.max_channel_delta, 3);
    assert_eq!(exact.differing_pixels, 1);
    assert!(!exact.passes(), "exact admits no difference");

    for (max_delta, max_pixels, passes) in
        [(3, 1, true), (2, 1, false), (3, 0, false), (255, 1, true)]
    {
        let tolerance = Tolerance {
            max_delta,
            max_pixels,
        };
        assert_eq!(tolerance.diff(&a, &e).passes(), passes, "{tolerance:?}");
    }
}

/// The diff map marks every differing pixel and dims the rest of `actual` to a quarter.
#[test]
fn the_diff_map_marks_every_differing_pixel() {
    let e = solid(2, 1, SrgbaU8::rgb(100, 100, 100));
    let a = with_texel(e.clone(), 1, 0, SrgbaU8::rgb(101, 100, 100));
    let report = Tolerance::EXACT.diff(&a, &e);
    assert_eq!(
        report.diff_image.texels(),
        [SrgbaU8::new(25, 25, 25, 255), SrgbaU8::new(255, 0, 0, 255)]
    );
}

#[test]
#[should_panic(expected = "image sizes differ")]
fn dimension_mismatch_panics() {
    let a = Image::blank(UVec2::new(4, 4));
    let e = Image::blank(UVec2::new(4, 5));
    let _ = Tolerance::default().diff(&a, &e);
}

/// A directory of its own under the system temp dir, gone on drop.
#[derive(Debug)]
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = env::temp_dir().join(format!("palantir-golden-{name}-{}", process::id()));
        fs::remove_dir_all(&dir).ok();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// An update run rewrites missing or failing goldens and leaves passing ones, and a pass clears
/// earlier failure output; without the flag a failure panics with artifacts and a missing golden
/// is written then failed. `assert_same` behaves alike and writes no golden.
#[test]
fn failures_leave_artifacts_updates_rewrite_and_passes_clear() {
    let dir = Scratch::new("update");
    let goldens = Goldens::new(&dir.0).with_tolerance(Tolerance {
        max_delta: 2,
        max_pixels: 16,
    });
    let red = |v: u8| solid(4, 4, SrgbaU8::rgb(v, 10, 10));
    let (base, near, far) = (red(10), red(11), red(50));
    let golden = goldens.golden_path("g");
    let output = dir.0.join("output").join("g");
    let stored = || load(&golden);

    goldens.check("g", &base, OnMismatch::Rewrite);
    assert_eq!(stored(), base, "a missing golden is written by an update");

    goldens.check("g", &near, OnMismatch::Rewrite);
    assert_eq!(stored(), base, "a passing golden is left as it is");

    fs::create_dir_all(&output).unwrap();
    goldens.check("g", &near, OnMismatch::Fail);
    assert!(
        !output.exists(),
        "a pass clears an earlier failure's output"
    );

    goldens.check("g", &far, OnMismatch::Rewrite);
    assert_eq!(stored(), far, "a failing golden is rewritten by an update");

    panic_probe::assert_panics_with("`g` does not match its golden", || {
        goldens.check("g", &base, OnMismatch::Fail);
    });
    assert!(
        output.join("actual.png").exists(),
        "and leaves its artifacts"
    );
    assert_eq!(stored(), far, "and keeps the golden");
    assert!(output.join("diff.png").exists(), "the diff map among them");

    let tall = solid(4, 5, SrgbaU8::rgb(10, 10, 10));
    panic_probe::assert_panics_with("its size          [4, 5]", || {
        goldens.check("g", &tall, OnMismatch::Fail);
    });
    for (file, written) in [("actual.png", &tall), ("expected.png", &far)] {
        assert_eq!(load(&output.join(file)), *written, "{file}");
    }
    assert!(
        !output.join("diff.png").exists(),
        "two sizes have no diff map, and the last failure's is gone"
    );

    panic_probe::assert_panics_with("no golden for `h`", || {
        goldens.check("h", &base, OnMismatch::Fail);
    });
    assert!(goldens.golden_path("h").exists(), "after it is written");

    let pair = dir.0.join("output").join("pair");
    fs::create_dir_all(&pair).unwrap();
    goldens.assert_same("pair", &near, &base);
    assert!(!pair.exists(), "a pair that passes clears its old output");
    panic_probe::assert_panics_with("differing pixels  16", || {
        goldens.assert_same("pair", &far, &base);
    });
    for (file, written) in [("actual.png", &far), ("expected.png", &base)] {
        assert_eq!(load(&pair.join(file)), *written, "{file}");
    }
    assert!(pair.join("diff.png").exists(), "and the diff map");
    panic_probe::assert_panics_with("expected          [4, 4]", || {
        goldens.assert_same("pair", &tall, &base);
    });
    assert_eq!(load(&pair.join("actual.png")), tall);
    assert!(
        !goldens.golden_path("pair").exists(),
        "comparing two images writes no golden"
    );
}

/// A golden is held to the adapter that wrote it, one by one: an update on another adapter adopts
/// the goldens it compares, and the rest still fail before any pixel diff, as does one with no
/// record. A run that names no adapter compares pixels alone, and an update of its own removes the
/// record of the one before.
#[test]
fn goldens_record_and_hold_their_adapter() {
    let dir = Scratch::new("adapter");
    let image = solid(2, 2, SrgbaU8::rgb(1, 2, 3));
    let first = Goldens::new(&dir.0).with_adapter("GPU A");
    let second = Goldens::new(&dir.0).with_adapter("GPU B");
    let stored = |name: &str| fs::read_to_string(first.adapter_path(name)).unwrap();

    first.check("a", &image, OnMismatch::Rewrite);
    panic_probe::assert_panics_with("no golden for `b`", || {
        first.check("b", &image, OnMismatch::Fail);
    });
    assert_eq!([stored("a"), stored("b")], ["GPU A", "GPU A"]);
    first.check("a", &image, OnMismatch::Fail);
    first.check("b", &image, OnMismatch::Fail);

    panic_probe::assert_panics_with("`a` was written on adapter \"GPU A\"", || {
        second.check("a", &image, OnMismatch::Fail);
    });
    second.check("a", &image, OnMismatch::Rewrite);
    assert_eq!([stored("a"), stored("b")], ["GPU B", "GPU A"]);
    second.check("a", &image, OnMismatch::Fail);
    panic_probe::assert_panics_with("`b` was written on adapter \"GPU A\"", || {
        second.check("b", &image, OnMismatch::Fail);
    });

    fs::remove_file(first.adapter_path("b")).unwrap();
    panic_probe::assert_panics_with("`b` was written on no recorded adapter", || {
        first.check("b", &image, OnMismatch::Fail);
    });
    let unnamed = Goldens::new(&dir.0);
    unnamed.check("b", &image, OnMismatch::Fail);
    unnamed.check("b", &image, OnMismatch::Rewrite);
    assert!(!first.adapter_path("b").exists(), "nothing to record");
    unnamed.check("a", &image, OnMismatch::Fail);
    assert_eq!(stored("a"), "GPU B", "a comparison leaves the record");
    let other = solid(2, 2, SrgbaU8::rgb(9, 2, 3));
    unnamed.check("a", &other, OnMismatch::Rewrite);
    assert!(!first.adapter_path("a").exists(), "another run's writer");
}

/// Every golden no name claims is an orphan, in name order, and so is its adapter record. A
/// missing directory holds none; one that cannot be read panics with its path.
#[test]
fn orphans_are_the_goldens_no_name_claims() {
    let dir = Scratch::new("orphans");
    let goldens = Goldens::new(&dir.0).with_adapter("GPU A");
    assert!(goldens.orphans([]).is_empty(), "no directory, no orphans");
    let image = solid(1, 1, SrgbaU8::rgb(0, 0, 0));
    for name in ["kept", "old", "older"] {
        goldens.check(name, &image, OnMismatch::Rewrite);
    }
    assert_eq!(
        goldens.orphans(["kept"]),
        [
            goldens.adapter_path("old"),
            goldens.golden_path("old"),
            goldens.adapter_path("older"),
            goldens.golden_path("older"),
        ],
    );
    assert!(goldens.orphans(["kept", "old", "older"]).is_empty());

    // A golden path that is no directory is a read error, not an empty suite.
    let blocked = Scratch::new("orphans-blocked");
    fs::create_dir_all(&blocked.0).unwrap();
    let golden = blocked.0.join("golden");
    fs::write(&golden, "").unwrap();
    panic_probe::assert_panics_with(&format!("read {}", golden.display()), || {
        Goldens::new(&blocked.0).orphans([])
    });
}
