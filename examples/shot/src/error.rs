//! Why an app did not run, or a script stopped.

use std::error;
use std::fmt::{self, Display, Formatter};
use std::io;
use std::num::NonZeroU32;
use std::path::PathBuf;

use palantir::glam::UVec2;
use palantir::{GpuRequestError, PlayError, WinitHostError};

use crate::script::ParseError;

/// A page label no page has.
#[derive(Debug)]
pub(crate) struct UnknownPage {
    label: String,
    pages: Vec<&'static str>,
}

impl UnknownPage {
    /// The index of `label` among `pages`, ignoring case; the first page for none.
    pub(crate) fn find(pages: &[&'static str], label: Option<&str>) -> Result<usize, Self> {
        let Some(label) = label else {
            return Ok(0);
        };
        let idx = pages
            .iter()
            .position(|page| page.eq_ignore_ascii_case(label));
        idx.ok_or_else(|| Self {
            label: label.to_owned(),
            pages: pages.to_vec(),
        })
    }
}

impl Display for UnknownPage {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "no page \"{}\"; the pages are: ", self.label)?;
        for (idx, page) in self.pages.iter().enumerate() {
            let separator = if idx == 0 { "" } else { ", " };
            write!(f, "{separator}\"{page}\"")?;
        }
        Ok(())
    }
}

impl error::Error for UnknownPage {}

/// Why a script stopped.
#[derive(Debug)]
pub(crate) enum ShotError {
    /// A file does not read: the script, or an earlier run's picture a shot compares with.
    Read {
        path: PathBuf,
        source: io::Error,
    },
    Parse(ParseError),
    Page(UnknownPage),
    /// The run would write its pictures into the folder it compares them with.
    SameFolder(PathBuf),
    /// A window past the largest texture the device holds.
    WindowTooLarge {
        size: UVec2,
        side_max: NonZeroU32,
    },
    /// The window did not settle at its launch, before the first step.
    Launch(PlayError),
    /// The app worked on past any time a sample takes.
    Busy,
    /// A step failed in the window: its line, and why.
    Play {
        line: usize,
        source: PlayError,
    },
    /// A zoom that would make a picture past the largest side.
    TooLarge {
        line: usize,
        /// The zoomed side, which a `u32` texel count need not hold.
        side: u64,
        max_side: u32,
    },
    /// A picture does not write.
    Write {
        path: PathBuf,
        source: io::Error,
    },
    /// The report does not write.
    Report(io::Error),
}

/// Each case names itself and its cause is its `source`, so a chain prints the cause once; a
/// script's parse error and an unknown page are their own words.
impl Display for ShotError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, .. } => write!(f, "{} does not read", path.display()),
            Self::Parse(error) => error.fmt(f),
            Self::Page(error) => error.fmt(f),
            Self::SameFolder(path) => write!(
                f,
                "the pictures would replace the ones they compare with in {}; name another folder \
                 with --out",
                path.display()
            ),
            Self::WindowTooLarge { size, side_max } => write!(
                f,
                "a window of {}x{} is past the {side_max} px a side the device holds",
                size.x, size.y
            ),
            Self::Launch(_) => f.write_str("the window did not settle at its launch"),
            Self::Busy => f.write_str("the app's work off the frame does not end"),
            Self::Play { line, .. } => write!(f, "line {line} failed"),
            Self::TooLarge {
                line,
                side,
                max_side,
            } => write!(
                f,
                "line {line}: the zoomed picture is {side} px a side, past max-side {max_side}; \
                 zoom less or take a smaller region"
            ),
            Self::Write { path, .. } => write!(f, "{} does not write", path.display()),
            Self::Report(_) => f.write_str("the report does not write"),
        }
    }
}

impl error::Error for ShotError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::Read { source, .. } | Self::Write { source, .. } | Self::Report(source) => {
                Some(source)
            }
            // Transparent: the `Display` is their own words.
            Self::Parse(error) => error.source(),
            Self::Page(error) => error.source(),
            Self::Launch(source) | Self::Play { source, .. } => Some(source),
            Self::SameFolder(_)
            | Self::Busy
            | Self::WindowTooLarge { .. }
            | Self::TooLarge { .. } => None,
        }
    }
}

impl From<ParseError> for ShotError {
    fn from(error: ParseError) -> Self {
        Self::Parse(error)
    }
}

impl From<UnknownPage> for ShotError {
    fn from(error: UnknownPage) -> Self {
        Self::Page(error)
    }
}

/// Why an app did not run as its command line asked, printed once through [`ErrorChain`](palantir::ErrorChain).
#[derive(Debug)]
pub(crate) enum RunError {
    /// Arguments that ask for nothing an app does.
    Usage,
    UnknownPage(UnknownPage),
    Gpu(GpuRequestError),
    Window(WinitHostError),
    Shot(ShotError),
}

impl Display for RunError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage => f.write_str(
                "the arguments are [--page PAGE | --shot SCRIPT [--out DIR] [--against DIR]]",
            ),
            Self::UnknownPage(error) => error.fmt(f),
            Self::Gpu(_) => f.write_str("no headless graphics device opened"),
            Self::Window(_) => f.write_str("the window did not run"),
            Self::Shot(error) => error.fmt(f),
        }
    }
}

impl error::Error for RunError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::Usage => None,
            // Transparent: the `Display` is their own words.
            Self::UnknownPage(error) => error.source(),
            Self::Shot(error) => error.source(),
            Self::Gpu(source) => Some(source),
            Self::Window(source) => Some(source),
        }
    }
}

impl From<UnknownPage> for RunError {
    fn from(error: UnknownPage) -> Self {
        Self::UnknownPage(error)
    }
}

impl From<GpuRequestError> for RunError {
    fn from(error: GpuRequestError) -> Self {
        Self::Gpu(error)
    }
}

impl From<WinitHostError> for RunError {
    fn from(error: WinitHostError) -> Self {
        Self::Window(error)
    }
}

impl From<ShotError> for RunError {
    fn from(error: ShotError) -> Self {
        Self::Shot(error)
    }
}
