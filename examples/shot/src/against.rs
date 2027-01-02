//! `--against DIR`: each shot compared with the picture of the same name an earlier run wrote,
//! at zero tolerance, so a change shows as the pixels it moved.

use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::Path;

use palantir::Image;
use palantir::glam::UVec2;
use palantir::golden::Tolerance;

use crate::error::ShotError;

/// How a shot compares with the earlier picture of its name.
#[derive(Debug, PartialEq)]
pub(crate) enum Comparison {
    /// The earlier run wrote no picture of this name.
    Missing,
    /// The earlier picture has another size, which no pixel compares across.
    OtherSize { earlier: UVec2 },
    /// The pixels that differ, and the largest difference of one channel; 0 and 0 for the same
    /// picture.
    Diff { pixels: u32, max_delta: u8 },
}

/// Compare `picture` with `earlier`'s PNG, writing the marked difference to `diff` when a pixel
/// differs; what an earlier run left there goes first, so a `diff` stands only for a difference
/// this run found. A missing earlier picture is [`Comparison::Missing`]; one that does not read is
/// [`ShotError::Read`], and a difference that does not write, or an old one that does not go,
/// [`ShotError::Write`], each naming its own file.
pub(crate) fn compare(
    picture: &Image,
    earlier: &Path,
    diff: &Path,
) -> Result<Comparison, ShotError> {
    let unwritten = |source| ShotError::Write {
        path: diff.to_path_buf(),
        source,
    };
    match fs::remove_file(diff) {
        Err(source) if source.kind() != ErrorKind::NotFound => return Err(unwritten(source)),
        _ => {}
    }
    let earlier = match read_png(earlier) {
        Ok(earlier) => earlier,
        Err(source) if source.kind() == ErrorKind::NotFound => return Ok(Comparison::Missing),
        Err(source) => {
            return Err(ShotError::Read {
                path: earlier.to_path_buf(),
                source,
            });
        }
    };
    if earlier.size() != picture.size() {
        return Ok(Comparison::OtherSize {
            earlier: earlier.size(),
        });
    }
    let report = Tolerance::EXACT.diff(picture, &earlier);
    if report.differing_pixels > 0 {
        write_png(&report.diff_image, diff).map_err(unwritten)?;
    }
    Ok(Comparison::Diff {
        pixels: report.differing_pixels,
        max_delta: report.max_channel_delta,
    })
}

/// The comparison's line of a shot's report.
pub(crate) fn report(
    out: &mut impl Write,
    earlier: &Path,
    comparison: &Comparison,
    diff: &Path,
) -> io::Result<()> {
    match comparison {
        Comparison::Missing => writeln!(out, "  against {}: missing", earlier.display()),
        Comparison::OtherSize { earlier: size } => writeln!(
            out,
            "  against {}: {}x{}, another size",
            earlier.display(),
            size.x,
            size.y
        ),
        Comparison::Diff {
            pixels: 0,
            max_delta: _,
        } => writeln!(out, "  against {}: the same", earlier.display()),
        Comparison::Diff { pixels, max_delta } => writeln!(
            out,
            "  against {}: {pixels} pixels differ, by at most {max_delta}; marked in {}",
            earlier.display(),
            diff.display()
        ),
    }
}

/// `path`'s PNG, as RGBA bytes. A file that does not open keeps its own error, so a caller can
/// tell a missing file from a broken one.
fn read_png(path: &Path) -> io::Result<Image> {
    Image::from_png(&fs::read(path)?).map_err(io::Error::other)
}

pub(crate) fn write_png(image: &Image, path: &Path) -> io::Result<()> {
    image.write_png(BufWriter::new(File::create(path)?))
}
