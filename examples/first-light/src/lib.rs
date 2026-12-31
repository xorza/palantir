//! First Light: a night at a telescope, and the picture that comes of it. An app made with
//! palantir's public API alone; the command line is the `shot` crate's.
//!
//! Start at `app`, which holds every part and hands it on. Then the parts, in the order the picture
//! goes through them: `night` is the sky and the clock, `process` wires the steps of `graph`,
//! `develop` makes a print by a `recipe`, and `pictures` works them all out on a thread of its own.
//! `timeline`, `tonight` and `settings` show the night and what it is planned by; the colors and the
//! glass are in `look`.

#![expect(
    unnameable_types,
    reason = "a test names `Action` for the app's type, and no one outside reads its cases"
)]

mod app;
mod bar;
mod chart;
mod curve;
mod develop;
mod graph;
mod look;
mod night;
mod noise;
mod pictures;
mod plan;
mod process;
mod recipe;
mod settings;
mod timeline;
mod tonight;

use std::process::ExitCode;

use palantir::{Size, WindowConfig, WinitHost};
use shot::Program;

pub use crate::app::{Action, FirstLight, View};

pub fn run() -> ExitCode {
    let window = WindowConfig::new("First Light")
        .with_inner_size(Size::new(1440.0, 900.0))
        .with_min_inner_size(Size::new(1000.0, 680.0));
    Program {
        name: env!("CARGO_PKG_NAME"),
        pages: View::ALL.map(View::label).to_vec(),
        open: |view, assets| FirstLight::open(View::ALL[view], assets),
        is_busy: FirstLight::is_busy,
        host: WinitHost::builder(app::WINDOW).window(window),
    }
    .run()
}
