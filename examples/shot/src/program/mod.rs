//! [`Program`]: an example app as its command line runs it.

use std::env;
use std::fmt::{self, Debug, Formatter};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use palantir::{
    AgentWindow, App, Assets, ErrorChain, Gpu, Harness, HarnessDepth, Image, PlayError,
    PowerPreference, Rect, RequestedGpu, WinitHost, WinitHostBuilder,
};
use tracing_subscriber::EnvFilter;

use crate::against;
use crate::error::{RunError, ShotError, UnknownPage};
use crate::folders::Folders;
use crate::mode::Mode;
use crate::report::{self, Legend};
use crate::script::{Region, Script, StepKind};

/// An app of one window, and the pages it opens on.
pub struct Program<A> {
    /// The binary's name, which its errors start with.
    pub name: &'static str,
    /// The label of each page, by which a command line and a script name it; the app opens on the
    /// first where they name none.
    pub pages: Vec<&'static str>,
    /// The app on the page at an index into [`Self::pages`].
    pub open: fn(usize, Assets) -> A,
    /// Whether it still works off the frame at what its window will show, which a script waits for
    /// after each step.
    pub is_busy: fn(&A) -> bool,
    /// What its window opens by.
    pub host: WinitHostBuilder<A>,
}

/// Hand-written: a derive would ask `A: Debug`, and the program holds no `A`.
impl<A> Debug for Program<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("Program")
            .field("name", &self.name)
            .field("pages", &self.pages)
            .field("open", &self.open)
            .field("is_busy", &self.is_busy)
            .field("host", &self.host)
            .finish()
    }
}

impl<A: App + 'static> Program<A> {
    /// Do what the process's arguments ask: the window, on the first page or on `--page PAGE`; or
    /// `--shot SCRIPT [--out DIR] [--against DIR]`, a script played with no desktop. An error is
    /// printed with its causes.
    pub fn run(self) -> ExitCode {
        // Logs go to stderr, so a script's report on stdout holds nothing else.
        tracing_subscriber::fmt()
            .with_env_filter(
                EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
            )
            .with_writer(io::stderr)
            .init();
        let name = self.name;
        match self.follow(env::args().skip(1)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                writeln!(io::stderr(), "{name}: {}", ErrorChain(&error)).ok();
                ExitCode::FAILURE
            }
        }
    }

    fn follow(self, args: impl Iterator<Item = String>) -> Result<(), RunError> {
        match Mode::of(&self.pages, args)? {
            Mode::Window { page } => {
                let open = self.open;
                let host = self
                    .host
                    .build(move |assets, _handle| Ok(open(page, assets)));
                Ok(host.and_then(WinitHost::run)?)
            }
            Mode::Shot {
                script,
                out,
                against,
            } => {
                let gpu = RequestedGpu::headless(PowerPreference::HighPerformance)?.gpu;
                let text = fs::read_to_string(&script).map_err(|source| ShotError::Read {
                    path: script,
                    source,
                })?;
                let script = Script::parse(&text).map_err(ShotError::from)?;
                let folders = Folders {
                    out: &out,
                    against: against.as_deref(),
                };
                Ok(self.play(gpu, &script, folders, &mut io::stdout().lock())?)
            }
        }
    }

    /// Play `script` on `gpu`, writing pictures into `folders` and the report into `report`.
    fn play(
        &self,
        gpu: Gpu,
        script: &Script,
        folders: Folders<'_>,
        report: &mut impl Write,
    ) -> Result<(), ShotError> {
        let out = folders.out;
        let header = &script.header;
        let page = UnknownPage::find(&self.pages, header.page.as_deref())?;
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
        let mut app = (self.open)(page, h.assets());
        let mut window = h.session(&mut app);
        let failed = |line| move |source| ShotError::Play { line, source };
        self.rest(&mut window, ShotError::Launch)?;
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
                    self.rest(&mut window, failed(line))?;
                }
                StepKind::Shot { name, region, zoom } => {
                    let region = match region {
                        None => None,
                        Some(Region::Rect(rect)) => Some(*rect),
                        Some(Region::At(at)) => Some(window.find(at).map_err(failed(line))?.rect),
                    };
                    let shot = window.screenshot(region).map_err(failed(line))?;
                    let picture = if zoom.get() > 1 {
                        let side =
                            u64::from(shot.image().size().max_element()) * u64::from(zoom.get());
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
                    against::write_png(&picture, &path).map_err(written(&path))?;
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
                    let shot = window.screenshot(Some(pixel)).map_err(failed(line))?;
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

    /// Settle `window` once its app has no work left off the frame.
    fn rest(
        &self,
        window: &mut impl AgentWindow<A>,
        failed: impl Fn(PlayError) -> ShotError,
    ) -> Result<(), ShotError> {
        let is_busy = self.is_busy;
        let start = Instant::now();
        loop {
            // Asked first, so the frames after a "no" show all the work gave.
            let busy = window
                .read(move |app: &A, _| is_busy(app))
                .map_err(&failed)?;
            window.settle().map_err(&failed)?;
            if !busy
                && !window
                    .read(move |app: &A, _| is_busy(app))
                    .map_err(&failed)?
            {
                return Ok(());
            }
            if start.elapsed() > WORK_MAX {
                return Err(ShotError::Busy);
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
}

/// How long a script waits for an app's work, far over what a sample's takes.
const WORK_MAX: Duration = Duration::from_secs(30);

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

#[cfg(test)]
mod tests;
