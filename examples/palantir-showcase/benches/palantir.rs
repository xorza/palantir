//! Every bench of palantir in one target, so one release link serves them all: the criterion
//! cases (`cargo bench-all`) and the studies its first argument names (`cargo damage-sweep`,
//! `cargo atlas-memory`, `cargo frame-times`).
//!
//! The drivers live in `palantir-tests` (`palantir_tests::bench`) and `palantir-render`, each in a
//! `bench.rs` at the place of the code it measures. The frame-level ones run
//! over the showcase's Controls page, which is why the target lives here: palantir cannot depend on the
//! crate that depends on it.

use palantir_showcase::bench::ControlsScene;
use palantir_tests::bench;
use std::process::ExitCode;

fn main() -> ExitCode {
    bench::main::<ControlsScene>()
}
