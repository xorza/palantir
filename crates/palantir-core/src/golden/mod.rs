//! Golden-image regression testing: render, compare against a stored PNG, and report how they
//! differ. Feature-gated so nothing pays for the PNG codec unless it asks.

mod row_stats;

use std::path::{Path, PathBuf};

use crate::golden::row_stats::RowStats;
use crate::primitives::paint::image::Image;
use std::env;
use std::fs;
use std::io;

/// How far an image may stray from its comparison, as a WPT fuzzy match: at most `max_pixels`
/// pixels may differ, none by more than `max_delta` per channel. [`Self::EXACT`] is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tolerance {
    /// The largest channel deviation any pixel may carry.
    pub max_delta: u8,
    /// How many pixels may differ at all.
    pub max_pixels: u32,
}

impl Tolerance {
    /// No pixel may differ. Goldens written by the comparing adapter diff at zero on an unchanged
    /// tree, so anything looser hides a change.
    pub const EXACT: Self = Self {
        max_delta: 0,
        max_pixels: 0,
    };

    /// Compares two equal-sized images under these thresholds.
    ///
    /// # Panics
    ///
    /// When the two differ in size.
    pub fn diff(self, actual: &Image, expected: &Image) -> DiffReport {
        assert_eq!(
            actual.size(),
            expected.size(),
            "image sizes differ: actual {} vs expected {}",
            actual.size(),
            expected.size(),
        );
        let mut diff_image = Image::blank(actual.size());
        let row_bytes = actual.size().x as usize * 4;
        let totals = actual
            .pixels
            .chunks_exact(row_bytes)
            .zip(expected.pixels.chunks_exact(row_bytes))
            .zip(diff_image.pixels.chunks_exact_mut(row_bytes))
            .map(|((a_row, e_row), d_row)| RowStats::scan_row(a_row, e_row, d_row))
            .fold(RowStats::default(), RowStats::merge);
        DiffReport {
            max_channel_delta: totals.max_delta,
            differing_pixels: totals.differing,
            diff_image,
            tolerance: self,
        }
    }
}

/// What one [`Tolerance::diff`] measured.
#[derive(Debug)]
pub struct DiffReport {
    /// The largest single-channel deviation found.
    pub max_channel_delta: u8,
    /// How many pixels differ at all.
    pub differing_pixels: u32,
    /// The two images overlaid, differing pixels marked.
    pub diff_image: Image,
    /// The tolerance the comparison ran under.
    pub tolerance: Tolerance,
}

impl DiffReport {
    /// Whether no pixel strays past `max_delta` and no more than `max_pixels` differ.
    pub const fn passes(&self) -> bool {
        self.max_channel_delta <= self.tolerance.max_delta
            && self.differing_pixels <= self.tolerance.max_pixels
    }
}

/// Set to anything non-empty to rewrite every golden the run touches.
const UPDATE: &str = "UPDATE_GOLDEN";

/// What a comparison does with a golden that is missing, fails, or was written on another adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OnMismatch {
    /// Write a missing golden, then fail; fail anything else.
    Fail,
    /// Rewrite it and pass: an [`UPDATE`] run.
    Rewrite,
}

/// A directory of golden images and the tolerance they are held to: goldens at
/// `<root>/golden/<name>.png`, each beside the `<name>.adapter` that names the adapter it was
/// written on, failure artifacts in `<root>/output/<name>/`.
#[derive(Debug, Clone)]
#[must_use]
pub struct Goldens {
    root: PathBuf,
    tolerance: Tolerance,
    adapter: Option<String>,
}

/// A comparison that failed: the two images and what [`Tolerance::diff`] measured, `None` for two
/// of different sizes, which it does not compare.
#[derive(Clone, Copy, Debug)]
struct Failure<'a> {
    actual: &'a Image,
    expected: &'a Image,
    report: Option<&'a DiffReport>,
}

impl Goldens {
    /// Rooted at `root`, usually a suite's directory under `CARGO_MANIFEST_DIR`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            tolerance: Tolerance::EXACT,
            adapter: None,
        }
    }

    /// Names the adapter this run draws on, as the suite's GPU reports it. Each golden is held to
    /// the adapter recorded when it was written: a run on another one, or a golden with no
    /// record, fails with that reason rather than a pixel diff. An `UPDATE_GOLDEN` run records
    /// this adapter for the goldens it compares, and leaves the others to theirs.
    pub fn with_adapter(mut self, adapter: impl Into<String>) -> Self {
        self.adapter = Some(adapter.into());
        self
    }

    /// The goldens and adapter records no name in `names` claims, sorted; a suite asserts this
    /// empty. A missing golden directory holds none.
    ///
    /// # Panics
    ///
    /// Panics when the golden directory exists and cannot be read.
    pub fn orphans<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Vec<PathBuf> {
        let claimed: Vec<&str> = names.into_iter().collect();
        let dir = self.root.join("golden");
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
            Err(error) => panic!("read {}: {error}", dir.display()),
        };
        let mut orphans: Vec<PathBuf> = entries
            .map(|entry| entry.expect("read golden directory entry").path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext == "png" || ext == "adapter")
                    && path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .is_none_or(|stem| !claimed.contains(&stem))
            })
            .collect();
        orphans.sort();
        orphans
    }

    /// How far apart two images may drift and still pass; [`Tolerance::EXACT`] by default.
    pub const fn with_tolerance(mut self, tolerance: Tolerance) -> Self {
        self.tolerance = tolerance;
        self
    }

    fn golden_path(&self, name: &str) -> PathBuf {
        self.root.join("golden").join(format!("{name}.png"))
    }

    fn adapter_path(&self, name: &str) -> PathBuf {
        self.root.join("golden").join(format!("{name}.adapter"))
    }

    fn output_dir(&self, name: &str) -> PathBuf {
        self.root.join("output").join(name)
    }

    /// Compares `actual` against the golden called `name`, panicking with the measured difference
    /// if it exceeds the tolerance.
    ///
    /// A missing golden is written and then *failed*, so a checkout with no goldens cannot report
    /// success. With `UPDATE_GOLDEN` set, a missing or failing golden is rewritten and passes. A
    /// pass clears an earlier failure's output.
    ///
    /// # Panics
    ///
    /// Panics when a file cannot be read or written; and, with no `UPDATE_GOLDEN`, when the images
    /// differ beyond the tolerance or in size, or the golden is missing or drawn on another adapter.
    #[track_caller]
    pub fn assert_matches(&self, name: &str, actual: &Image) {
        let on_mismatch = if env::var_os(UPDATE).is_some_and(|value| !value.is_empty()) {
            OnMismatch::Rewrite
        } else {
            OnMismatch::Fail
        };
        self.check(name, actual, on_mismatch);
    }

    /// Compares `actual` against `expected`, two images the caller holds, under the same
    /// tolerance; failure writes both and a difference map to `output/<name>/`.
    ///
    /// # Panics
    ///
    /// Panics when the images differ beyond the tolerance, or in size.
    #[track_caller]
    pub fn assert_same(&self, name: &str, actual: &Image, expected: &Image) {
        let output = self.output_dir(name);
        let report = self.compare(actual, expected);
        if report.as_ref().is_some_and(DiffReport::passes) {
            Self::clear_output(&output);
            return;
        }
        let stats = self.record_failure(
            &output,
            Failure {
                actual,
                expected,
                report: report.as_ref(),
            },
        );
        panic!("`{name}`: the two images differ:\n{stats}");
    }

    #[track_caller]
    fn check(&self, name: &str, actual: &Image, on_mismatch: OnMismatch) {
        let golden = self.golden_path(name);
        let output = self.output_dir(name);
        if !golden.exists() {
            fs::create_dir_all(golden.parent().expect("golden path has a directory"))
                .expect("create golden directory");
            save(actual, &golden);
            self.record_adapter(name);
            if on_mismatch == OnMismatch::Rewrite {
                return;
            }
            panic!(
                "no golden for `{name}` — wrote {}.\nLook at it, and re-run if it is what you meant to draw.",
                golden.display()
            );
        }

        if on_mismatch == OnMismatch::Fail {
            self.check_adapter(name);
        }
        let expected = load(&golden);
        let report = self.compare(actual, &expected);
        let passes = report.as_ref().is_some_and(DiffReport::passes);
        if on_mismatch == OnMismatch::Rewrite {
            if !passes {
                save(actual, &golden);
            }
            self.record_adapter(name);
        }
        if passes || on_mismatch == OnMismatch::Rewrite {
            Self::clear_output(&output);
            return;
        }
        let stats = self.record_failure(
            &output,
            Failure {
                actual,
                expected: &expected,
                report: report.as_ref(),
            },
        );
        panic!(
            "`{name}` does not match its golden:\n{stats}\n\
             Re-run with {UPDATE}=1 once the change is the one you wanted."
        );
    }

    /// What the tolerance measures between the two, `None` where their sizes differ.
    fn compare(&self, actual: &Image, expected: &Image) -> Option<DiffReport> {
        (actual.size() == expected.size()).then(|| self.tolerance.diff(actual, expected))
    }

    #[track_caller]
    fn check_adapter(&self, name: &str) {
        let Some(adapter) = &self.adapter else {
            return;
        };
        let record = self.adapter_path(name);
        let writer = match fs::read_to_string(&record) {
            Ok(stored) if stored == *adapter => return,
            Ok(stored) => format!("written on adapter {stored:?}"),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                "written on no recorded adapter".to_owned()
            }
            Err(error) => panic!("read {}: {error}", record.display()),
        };
        panic!(
            "the golden `{name}` was {writer}, and this run draws on {adapter:?}.\n\
             Re-run with {UPDATE}=1 to adopt this adapter's goldens."
        );
    }

    // A run that names no adapter removes the record, which names an earlier writer.
    fn record_adapter(&self, name: &str) {
        let record = self.adapter_path(name);
        let recorded = match &self.adapter {
            Some(adapter) => fs::write(&record, adapter),
            None => match fs::remove_file(&record) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                removed => removed,
            },
        };
        recorded.unwrap_or_else(|error| panic!("record {}: {error}", record.display()));
    }

    /// Writes the failure's images to `output`, in place of an earlier failure's, and words what was
    /// measured.
    fn record_failure(&self, output: &Path, failure: Failure<'_>) -> String {
        let Failure {
            actual,
            expected,
            report,
        } = failure;
        Self::clear_output(output);
        fs::create_dir_all(output).expect("create golden output directory");
        save(actual, &output.join("actual.png"));
        save(expected, &output.join("expected.png"));
        let Some(report) = report else {
            return format!(
                "  its size          {}\n  \
                 expected          {}\n  \
                 written to        {}",
                actual.size(),
                expected.size(),
                output.display(),
            );
        };
        save(&report.diff_image, &output.join("diff.png"));
        format!(
            "  max channel delta {}\n  \
             differing pixels  {}\n  \
             allowed           {} per channel, {} pixels\n  \
             written to        {}",
            report.max_channel_delta,
            report.differing_pixels,
            self.tolerance.max_delta,
            self.tolerance.max_pixels,
            output.display(),
        )
    }

    fn clear_output(output: &Path) {
        match fs::remove_dir_all(output) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => panic!("clear {}: {error}", output.display()),
        }
    }
}

fn load(path: &Path) -> Image {
    fs::read(path)
        .and_then(|bytes| Image::from_png(&bytes).map_err(io::Error::other))
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn save(image: &Image, path: &Path) {
    fs::File::create(path)
        .and_then(|file| image.write_png(io::BufWriter::new(file)))
        .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

#[cfg(test)]
mod tests;
