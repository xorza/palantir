//! First Light: a night at a telescope, and the picture that comes of it. An app made with
//! palantir's public API alone; the command line is the `shot` crate's.
//!
//! [`FirstLight`] holds each part and hands it on: `night` is the sky and the clock, `settings` the
//! mount, and `tonight`, `process` and `develop` are the views of the bar. The colors are in `look`.

#![expect(
    unnameable_types,
    reason = "a test names `Action` for the app's type, and no one outside reads its cases"
)]

mod action;
mod bar;
mod chart;
mod curve;
mod develop;
mod first_light;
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
mod view;

use std::process::ExitCode;

use palantir::{Size, WindowConfig, WinitHost};
use shot::Program;

pub use crate::action::Action;
pub use crate::first_light::FirstLight;
pub use crate::view::View;

pub fn run() -> ExitCode {
    let window = WindowConfig::new("First Light")
        .with_inner_size(Size::new(1440.0, 900.0))
        .with_min_inner_size(Size::new(1000.0, 680.0));
    Program {
        name: env!("CARGO_PKG_NAME"),
        pages: View::ALL.map(View::label).to_vec(),
        open: |view, assets| FirstLight::open(View::ALL[view], assets),
        is_busy: FirstLight::is_busy,
        host: WinitHost::builder(first_light::WINDOW).window(window),
    }
    .run()
}
