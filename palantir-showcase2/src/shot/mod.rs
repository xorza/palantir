//! `palantir-showcase2 --shot SCRIPT [--out DIR] [--against DIR]`: the tour played from a script on a
//! window with no desktop, its pictures written as PNGs and a report of each step printed, for an
//! agent that checks a change by looking at it. One process a script, so a run never shows a
//! stale build.

mod against;
mod report;
pub(crate) mod script;
pub(crate) mod shot_name;

use std::error;
use std::fmt::{self, Display, Formatter};
use std::fs;
use std::io::{self, Write};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use palantir::glam::UVec2;
use palantir::{AgentWindow, Gpu, Harness, HarnessDepth, Image, PlayError, Rect, RequestedGpu};

use crate::catalog;
use crate::error::RunError;
use crate::page::Page;
use crate::shell::Shell;
use crate::shot::report::Legend;
use crate::shot::script::{ParseError, Region, Script, StepKind};

/// Where pictures go when the call names no folder.
const DEFAULT_OUT: &str = "target/shot";

/// A page label no page has.
#[derive(Debug)]
pub(crate) struct UnknownPage {
    label: String,
    pages: Vec<&'static str>,
}

impl UnknownPage {
    /// The page labelled `label`, ignoring case; the first page for none.
    fn find(label: Option<&str>) -> Result<Page, Self> {
        let Some(label) = label else {
            return Ok(Page::ALL[0]);
        };
        catalog::find(label).ok_or_else(|| Self {
            label: label.to_owned(),
            pages: Page::ALL.map(|page| catalog::entry(page).label).to_vec(),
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

/// What the command line asks.
#[derive(Debug)]
pub(crate) enum Mode {
    /// The window, open on `page`.
    Window { page: Page },
    /// A script played with no desktop, its pictures written into `out` and compared with the ones
    /// in `against`.
    Shot {
        script: PathBuf,
        out: PathBuf,
        against: Option<PathBuf>,
    },
}

impl Mode {
    /// The mode `args` ask, or why they are refused: the usage, or a page the tour lacks.
    pub(crate) fn of(mut args: impl Iterator<Item = String>) -> Result<Self, RunError> {
        let Some(first) = args.next() else {
            return Ok(Self::Window { page: Page::ALL[0] });
        };
        if first == "--page" {
            let label = args.next().ok_or(RunError::Usage)?;
            if args.next().is_some() {
                return Err(RunError::Usage);
            }
            let page = UnknownPage::find(Some(&label))?;
            return Ok(Self::Window { page });
        }
        if first != "--shot" {
            return Err(RunError::Usage);
        }
        let script = PathBuf::from(args.next().ok_or(RunError::Usage)?);
        let mut out = None;
        let mut against = None;
        while let Some(flag) = args.next() {
            let slot = match flag.as_str() {
                "--out" => &mut out,
                "--against" => &mut against,
                _ => return Err(RunError::Usage),
            };
            if slot.is_some() {
                return Err(RunError::Usage);
            }
            *slot = Some(PathBuf::from(args.next().ok_or(RunError::Usage)?));
        }
        Ok(Self::Shot {
            script,
            out: out.unwrap_or_else(|| PathBuf::from(DEFAULT_OUT)),
            against,
        })
    }
}

/// Play the script at `script` on a headless device, its report on stdout.
pub(crate) fn shots(script: &Path, folders: Folders<'_>) -> Result<(), RunError> {
    let gpu = RequestedGpu::headless(palantir::PowerPreference::HighPerformance)?.gpu;
    Ok(run(gpu, script, folders, &mut io::stdout().lock())?)
}

/// The folders a run writes into and compares against.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Folders<'a> {
    pub(crate) out: &'a Path,
    /// Where an earlier run's pictures are, each shot compared with the one of its name.
    pub(crate) against: Option<&'a Path>,
}

impl Folders<'_> {
    /// Create `out`, and refuse an `against` that is the same folder by any name.
    fn prepare(self) -> Result<(), ShotError> {
        fs::create_dir_all(self.out).map_err(|source| ShotError::Write {
            path: self.out.to_path_buf(),
            source,
        })?;
        let Some(against) = self.against else {
            return Ok(());
        };
        let earlier = match fs::canonicalize(against) {
            Ok(earlier) => earlier,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(source) => {
                return Err(ShotError::Read {
                    path: against.to_path_buf(),
                    source,
                });
            }
        };
        let out = fs::canonicalize(self.out).map_err(|source| ShotError::Read {
            path: self.out.to_path_buf(),
            source,
        })?;
        if earlier == out {
            return Err(ShotError::SameFolder(self.out.to_path_buf()));
        }
        Ok(())
    }
}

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
            Self::SameFolder(_) | Self::WindowTooLarge { .. } | Self::TooLarge { .. } => None,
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

/// Play the script at `script` on `gpu`, writing pictures into `folders` and the report into
/// `report`.
pub(crate) fn run(
    gpu: Gpu,
    script: &Path,
    folders: Folders<'_>,
    report: &mut impl Write,
) -> Result<(), ShotError> {
    let text = fs::read_to_string(script).map_err(|source| ShotError::Read {
        path: script.to_path_buf(),
        source,
    })?;
    play(gpu, &Script::parse(&text)?, folders, report)
}

/// Play `script` on `gpu`; see [`run`].
pub(crate) fn play(
    gpu: Gpu,
    script: &Script,
    folders: Folders<'_>,
    report: &mut impl Write,
) -> Result<(), ShotError> {
    let out = folders.out;
    let header = &script.header;
    let page = UnknownPage::find(header.page.as_deref())?;
    let side_max = gpu.max_texture_dimension();
    if header.size.max_element() > side_max.get() {
        return Err(ShotError::WindowTooLarge {
            size: header.size,
            side_max,
        });
    }
    folders.prepare()?;
    let mut h = Harness::builder(header.size)
        .system_scale(header.scale)
        .depth(HarnessDepth::gpu(gpu))
        .actions()
        .build();
    h.set_system_color_scheme(header.scheme);
    let mut shell = Shell::open(page, h.assets());
    let mut window = h.session(&mut shell);
    let failed = |line| move |source| ShotError::Play { line, source };
    window.settle().map_err(ShotError::Launch)?;
    let written = |path: &Path| {
        let path = path.to_path_buf();
        move |source| ShotError::Write { path, source }
    };
    for step in &script.steps {
        let line = step.line;
        match &step.kind {
            StepKind::Act(action) => {
                window
                    .play(std::slice::from_ref(action))
                    .map_err(|failed_step| failed(line)(failed_step.source))?;
            }
            StepKind::Shot { name, region, zoom } => {
                let region = match region {
                    None => None,
                    Some(Region::Rect(rect)) => Some(*rect),
                    Some(Region::At(at)) => Some(window.find(at).map_err(failed(line))?.rect),
                };
                let shot = window.shot(region).map_err(failed(line))?;
                let picture = if zoom.get() > 1 {
                    let side = u64::from(shot.image().size().max_element()) * u64::from(zoom.get());
                    if side > u64::from(header.max_side.get()) {
                        return Err(ShotError::TooLarge {
                            line,
                            side,
                            max_side: header.max_side.get(),
                        });
                    }
                    shot.image().magnified(*zoom)
                } else {
                    shot.image().fitted(header.max_side)
                };
                let path = out.join(format!("{name}.png"));
                write_png(&picture, &path).map_err(written(&path))?;
                let widgets = window.widgets(None).map_err(failed(line))?;
                let legend = Legend::of(&shot, picture.size(), &widgets);
                report::shot(report, &path, &shot, picture.size(), &legend)
                    .map_err(ShotError::Report)?;
                if let Some(against) = folders.against {
                    compare(
                        &picture,
                        &against.join(format!("{name}.png")),
                        &out.join(format!("{name}.diff.png")),
                        report,
                    )?;
                }
            }
            StepKind::Probe(point) => {
                let pixel = Rect::new(point.x, point.y, 1.0, 1.0);
                let shot = window.shot(Some(pixel)).map_err(failed(line))?;
                let image = shot.image();
                let center = image.size() / 2;
                let texel = image.texel(center);
                report::probe(report, *point, texel).map_err(ShotError::Report)?;
            }
            StepKind::Widgets(filter) => {
                let widgets = window.widgets(filter.as_deref()).map_err(failed(line))?;
                report::widgets(report, &widgets).map_err(ShotError::Report)?;
            }
        }
    }
    Ok(())
}

/// Compare `picture` with the earlier one at `earlier`, the difference marked in `diff`, and
/// report how they compare.
fn compare(
    picture: &Image,
    earlier: &Path,
    diff: &Path,
    report: &mut impl Write,
) -> Result<(), ShotError> {
    let comparison = against::compare(picture, earlier, diff)?;
    against::report(report, earlier, &comparison, diff).map_err(ShotError::Report)
}

/// `path`'s PNG, as RGBA bytes. A file that does not open keeps its own error, so a caller can
/// tell a missing file from a broken one.
fn read_png(path: &Path) -> io::Result<Image> {
    Image::from_png(&fs::read(path)?)
}

fn write_png(image: &Image, path: &Path) -> io::Result<()> {
    image.write_png(io::BufWriter::new(fs::File::create(path)?))
}

#[cfg(test)]
mod tests;
