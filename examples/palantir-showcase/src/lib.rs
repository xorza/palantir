//! The palantir showcase: a page for each part of the library, with the code that draws it. The
//! command line is the `shot` crate's.
//!
//! A library, as egui's `egui_demo_lib`: it reaches palantir's public API alone, so it shows what an
//! application can write.

#![expect(
    unnameable_types,
    reason = "a test names `Action` for the app's type, and no one outside reads its cases"
)]

mod app;
mod bar;
#[cfg(feature = "internals")]
pub mod bench;
pub mod cube_renderer;
mod demo;
mod job;
mod look;
mod made_image;
mod pages;
mod rail;
mod style;
#[cfg(test)]
mod tests;

use std::process::ExitCode;

use palantir::{Size, WindowConfig, WinitHost};
use shot::Program;

pub use crate::app::{Action, MAIN_WINDOW, Showcase};

pub fn run() -> ExitCode {
    let window = WindowConfig::new("palantir showcase").with_inner_size(Size::new(1440.0, 960.0));
    Program {
        name: env!("CARGO_PKG_NAME"),
        pages: Showcase::page_names().collect(),
        open: Showcase::open,
        // Its one job is there to be seen at work.
        is_busy: |_| false,
        // The windows page shows what a pass costs.
        host: WinitHost::builder(MAIN_WINDOW)
            .window(window)
            .collect_gpu_stats(true),
    }
    .run()
}

/// What the integration tests reach.
#[cfg(feature = "internals")]
pub mod internals {
    use palantir::{Assets, Configure, Panel, SizeSpec, WidgetId};

    use crate::app::{Showcase, Ui};
    use crate::job::Job;
    use crate::pages::{self, PAGES, materials};

    /// One page alone, without the rail and the bar.
    #[derive(Debug)]
    pub struct PageScene {
        app: Showcase,
    }

    impl PageScene {
        /// # Panics
        ///
        /// When no page has the name.
        pub fn new(name: &str, assets: Assets) -> Self {
            Self {
                app: Showcase::open(pages::named(name), assets),
            }
        }

        pub fn record(&self, ui: &mut Ui) {
            let page = &PAGES[self.app.page];
            Panel::vstack()
                .auto_id()
                .size(SizeSpec::FILL_W)
                .gap(28.0)
                .show(ui, |ui| (page.show)(ui, &self.app));
        }
    }

    /// Whether the job of the windows page still counts, or counted what no frame shows yet.
    pub fn is_job_busy(app: &Showcase) -> bool {
        app.pages.windows.job.as_ref().is_some_and(Job::is_busy)
    }

    pub fn materials_popup_button() -> WidgetId {
        materials::popup_button()
    }
}
