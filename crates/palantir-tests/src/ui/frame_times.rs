//! `cargo frame-times`: the frames of each `integration/frame` case one by one. Criterion divides
//! a batch by its count, so one frame that stalls among a thousand reads as a small rise.

use crate::bench::scene::Scene;
use crate::ui::bench::{Arm, ArmRun};
use palantir_render::bench::backends::Backends;
use std::hint::black_box;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Two frames past the 99.9th percentile. At 60 Hz it is half a minute.
const FRAMES: usize = 2_000;

/// What a run under `cargo test`, which passes no `--bench`, checks the study with.
const TRIAL_FRAMES: usize = 2;

/// Print a row a case: its percentiles, its slowest frame and which one that was, from 1 at the
/// first after the scene settled.
#[expect(clippy::print_stdout, reason = "the report is what the study is for")]
pub(crate) fn study<S: Scene>(args: &[String]) -> ExitCode {
    let timed = args.iter().any(|arg| arg == "--bench");
    let mut times = vec![Duration::ZERO; if timed { FRAMES } else { TRIAL_FRAMES }];
    println!(
        "{:<20} {:>10} {:>10} {:>10} {:>10}  at frame",
        "case", "p50", "p99", "p99.9", "slowest"
    );
    let backends = Backends::probe();
    for backend in backends.all() {
        for arm in Arm::ALL {
            let mut run = ArmRun::<S>::open(arm, backend, &backends);
            for time in &mut times {
                let start = Instant::now();
                black_box(run.step());
                *time = start.elapsed();
            }
            let FrameTimes {
                p50,
                p99,
                p999,
                slowest,
                slowest_number,
            } = FrameTimes::of(&mut times);
            let case = format!("{}/{}", backend.id(), arm.label());
            println!(
                "{case:<20} {p50:>10.1?} {p99:>10.1?} {p999:>10.1?} {slowest:>10.1?}  {slowest_number}"
            );
        }
    }
    ExitCode::SUCCESS
}

/// How long the frames of one run took. A percentile is a frame that ran, by nearest rank, as a
/// value between two would name a time no frame took.
#[derive(Debug, PartialEq, Eq)]
struct FrameTimes {
    p50: Duration,
    p99: Duration,
    p999: Duration,
    slowest: Duration,
    slowest_number: usize,
}

impl FrameTimes {
    /// Sorts `times`, which come in the order the frames ran.
    fn of(times: &mut [Duration]) -> Self {
        let (at, &slowest) = times
            .iter()
            .enumerate()
            .max_by_key(|&(_, time)| time)
            .expect("a run times at least one frame");
        times.sort_unstable();
        let permille = |share: usize| times[(share * times.len()).div_ceil(1_000) - 1];
        Self {
            p50: permille(500),
            p99: permille(990),
            p999: permille(999),
            slowest,
            slowest_number: at + 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2,000 frames that took 2,000 ns down to 1 ns: the 1,000th, 1,980th and 1,998th shortest, and
    /// the first was the slowest. Three frames round every rank up; one is all of them.
    #[test]
    fn percentiles_are_frames_that_ran() {
        let summary = |times: &[u64]| {
            let mut times: Vec<_> = times.iter().copied().map(Duration::from_nanos).collect();
            let of = FrameTimes::of(&mut times);
            let nanos = [of.p50, of.p99, of.p999, of.slowest].map(|time| time.as_nanos());
            (nanos, of.slowest_number)
        };
        let falling: Vec<u64> = (1..=2_000).rev().collect();
        assert_eq!(summary(&falling), ([1_000, 1_980, 1_998, 2_000], 1));
        assert_eq!(summary(&[1, 3, 2]), ([2, 3, 3, 3], 2));
        assert_eq!(summary(&[7]), ([7; 4], 1));
    }
}
