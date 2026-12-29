//! The studies the bench target runs by name in place of its criterion cases, one-shot reports
//! with command lines of their own that share the target and so its one release link, and how a
//! command line picks a run.

use crate::bench::scene::Scene;
use crate::damage;
use crate::gpu::atlas_memory;
use crate::ui::frame_times;
use palantir_render::bench::backends::Backend;
use std::process::ExitCode;

/// A study, named by the first argument of the bench target's command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Study {
    /// `cargo damage-sweep`: each way of repainting a frame's damage, timed and scored.
    DamageSweep,
    /// `cargo atlas-memory`: what each GPU atlas holds over the bench scenes.
    AtlasMemory,
    /// `cargo frame-times`: the frames of each `integration/frame` case one by one, and so the
    /// slowest.
    FrameTimes,
}

impl Study {
    const ALL: [Self; 3] = [Self::DamageSweep, Self::AtlasMemory, Self::FrameTimes];

    const fn name(self) -> &'static str {
        match self {
            Self::DamageSweep => "damage-sweep",
            Self::AtlasMemory => "atlas-memory",
            Self::FrameTimes => "frame-times",
        }
    }

    /// Whether it measures nothing without a device.
    const fn needs_gpu(self) -> bool {
        match self {
            Self::DamageSweep | Self::AtlasMemory => true,
            Self::FrameTimes => false,
        }
    }

    /// Run the study over `S` with `args`, its command line past its name.
    pub(super) fn run<S: Scene>(self, args: Vec<String>) -> ExitCode {
        match self {
            Self::DamageSweep => damage::bench::sweep::run::<S>(args),
            Self::AtlasMemory => atlas_memory::bench::study::<S>(&args),
            Self::FrameTimes => frame_times::study::<S>(&args),
        }
    }

    /// Every study once through `run`, to the first that fails. A run whose cases had no `gpu`
    /// leaves out those that need one and says so on stderr, where one asked for by name fails.
    #[expect(
        clippy::print_stderr,
        reason = "the notice is what keeps missing studies from reading as a full run"
    )]
    pub(super) fn run_all(gpu: Option<Backend>, run: impl FnMut(Self) -> ExitCode) -> ExitCode {
        if gpu.is_none() {
            eprintln!("palantir benches: no GPU, so only the studies that need none");
        }
        Self::ALL
            .into_iter()
            .filter(|study| gpu.is_some() || !study.needs_gpu())
            .map(run)
            .find(|&code| code != ExitCode::SUCCESS)
            .unwrap_or(ExitCode::SUCCESS)
    }
}

/// What one run of the bench target does, from its command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Invocation {
    /// The study named, with the arguments past its name.
    Study(Study, Vec<String>),
    /// The criterion cases, which read the arguments themselves.
    Cases,
    /// No argument at all, as `cargo test` runs the target: every case once, then every study the
    /// run's devices allow once.
    Everything,
}

impl Invocation {
    /// The run `args` asks for: a study where its first argument but `--bench`, which
    /// `cargo bench` adds, and `--`, which an alias's own `--` leaves before a user's, names one,
    /// with the rest past the name; the criterion cases for any other; everything for none.
    pub(super) fn of(args: impl IntoIterator<Item = String>) -> Self {
        let mut args: Vec<String> = args.into_iter().filter(|arg| arg != "--").collect();
        if args.is_empty() {
            return Self::Everything;
        }
        let named = args.iter().position(|arg| arg != "--bench").and_then(|at| {
            Study::ALL
                .into_iter()
                .find(|study| study.name() == args[at])
                .map(|study| (at, study))
        });
        let Some((at, study)) = named else {
            return Self::Cases;
        };
        args.remove(at);
        Self::Study(study, args)
    }
}

#[cfg(test)]
mod tests {
    use crate::bench::study::{Invocation, Study};
    use palantir_render::bench::backends::Backend;
    use std::process::ExitCode;

    fn of(args: &[&str]) -> Invocation {
        Invocation::of(args.iter().map(|&arg| arg.to_owned()))
    }

    /// The studies run in order to the first failure: all with a GPU, and without one those that
    /// need none.
    #[test]
    fn a_run_without_a_gpu_leaves_out_the_studies_that_need_one() {
        const DONE: ExitCode = ExitCode::SUCCESS;
        const FAILED: ExitCode = ExitCode::FAILURE;
        let run = |gpu, code| {
            let mut ran = Vec::new();
            let answer = Study::run_all(gpu, |study| {
                ran.push(study);
                code
            });
            (ran, answer)
        };
        assert_eq!(run(Some(Backend::Gpu), DONE), (Study::ALL.to_vec(), DONE));
        assert_eq!(
            run(Some(Backend::Gpu), FAILED),
            (vec![Study::DamageSweep], FAILED)
        );
        assert_eq!(run(None, DONE), (vec![Study::FrameTimes], DONE));
        assert_eq!(run(None, FAILED), (vec![Study::FrameTimes], FAILED));
    }

    /// A study's name, first past `--bench` and any `--`, selects it and leaves the rest:
    /// `cargo damage-sweep -- scene/pair/` arrives as `damage-sweep -- scene/pair/ --bench` and
    /// runs the sweep over `scene/pair/ --bench`. A filter, a criterion flag and `--bench` alone
    /// run the cases; no argument runs everything.
    #[test]
    fn the_first_argument_names_the_run() {
        let owned = |args: &[&str]| args.iter().map(|&arg| arg.to_owned()).collect();
        assert_eq!(
            of(&["damage-sweep", "--", "scene/pair/", "--bench"]),
            Invocation::Study(Study::DamageSweep, owned(&["scene/pair/", "--bench"]))
        );
        assert_eq!(
            of(&["--bench", "atlas-memory"]),
            Invocation::Study(Study::AtlasMemory, owned(&["--bench"]))
        );
        assert_eq!(
            of(&["atlas-memory"]),
            Invocation::Study(Study::AtlasMemory, Vec::new())
        );
        assert_eq!(
            of(&["frame-times", "--bench"]),
            Invocation::Study(Study::FrameTimes, owned(&["--bench"]))
        );
        assert_eq!(of(&["^atomic/", "--bench"]), Invocation::Cases);
        assert_eq!(
            of(&["--save-baseline", "damage-sweep", "--bench"]),
            Invocation::Cases
        );
        assert_eq!(of(&["--bench"]), Invocation::Cases);
        assert_eq!(of(&["--"]), Invocation::Everything);
        assert_eq!(of(&[]), Invocation::Everything);
    }
}
