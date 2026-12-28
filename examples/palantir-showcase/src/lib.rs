//! The palantir widget tour. `run` wires the winit host, open on the first page or on
//! `--page PAGE`, or with `--shot SCRIPT [--out DIR] [--against DIR]` plays a script on a window
//! with no desktop (`shot`); the rail and the page table are in `shell`, pages in `pages`, the
//! look in `scaffold`.
//!
//! A library, as egui's `egui_demo_lib`: it reaches palantir's public API alone, so the tour shows
//! what an application can write.

#![expect(
    unnameable_types,
    reason = "a test names `Action` for the shell's type, and no one outside reads its cases"
)]

mod action;
mod app_state;
mod appearance;
#[cfg(feature = "internals")]
pub mod bench;
pub mod cube_renderer;
mod error;
mod job;
mod knob_action;
mod made_image;
mod page_states;
mod pages;
mod route;
mod scaffold;
mod shell;
mod shell_action;
mod shot;

use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

use palantir::{ErrorChain, Size, WindowConfig, WinitHost};
use tracing_subscriber::EnvFilter;

pub use crate::action::Action;
use crate::error::RunError;
pub use crate::shell::{MAIN_WINDOW, Shell};
use crate::shot::Mode;

pub fn run() -> ExitCode {
    // Logs go to stderr, so a shot's report on stdout holds nothing else.
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(io::stderr)
        .init();
    let result = match Mode::of(env::args().skip(1)) {
        Ok(Mode::Window { page }) => window(page),
        Ok(Mode::Shot {
            script,
            out,
            against,
        }) => shot::shots(
            &script,
            shot::Folders {
                out: &out,
                against: against.as_deref(),
            },
        ),
        Err(usage) => Err(usage),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            writeln!(io::stderr(), "showcase: {}", ErrorChain(&error)).ok();
            ExitCode::FAILURE
        }
    }
}

fn window(page: usize) -> Result<(), RunError> {
    Ok(WinitHost::builder(MAIN_WINDOW)
        .window(WindowConfig::new("palantir showcase").with_inner_size(Size::new(1600.0, 1000.0)))
        .build(move |assets, _handle| Shell::open(page, assets))
        .and_then(WinitHost::run)?)
}

/// What the visual tests reach: a page recorded as its card records its body.
#[cfg(feature = "internals")]
pub mod internals {
    use crate::action::Ui;
    use palantir::{Assets, ColorScheme, Configure, Palette, Panel, WidgetId};

    use crate::app_state::AppState;
    use crate::job::Job;
    use crate::pages::materials;
    use crate::scaffold::PAGE_GAP;
    use crate::scaffold::kit::Kits;
    use crate::shell::Shell;

    /// One page of the tour, its body recorded as [`Shell`]'s card records it.
    #[derive(Debug)]
    pub struct PageScene {
        app: AppState,
        kits: Kits,
        scheme: ColorScheme,
        palette: Palette,
    }

    impl PageScene {
        /// The page labelled `label`.
        ///
        /// # Panics
        ///
        /// When no page has the label.
        pub fn new(label: &str, scheme: ColorScheme, palette: Palette, assets: Assets) -> Self {
            let page = Shell::page_idx(label).expect("the tour has the page");
            let mut app = AppState::new(page, assets);
            app.refresh();
            Self {
                app,
                kits: Kits::default(),
                scheme,
                palette,
            }
        }

        pub fn record(&self, ui: &mut Ui) {
            let k = self.kits.kit(self.scheme, &self.palette);
            Panel::vstack().auto_id().gap(PAGE_GAP).show(ui, |ui| {
                Shell::page_body(self.app.route.active, ui, &self.app, k);
            });
        }
    }

    /// Whether the background job of `shell` still counts, or counted what no frame shows yet.
    pub fn is_job_busy(shell: &Shell) -> bool {
        shell.app.job.as_ref().is_some_and(Job::is_busy)
    }

    pub fn materials_popup_button() -> WidgetId {
        materials::popup_button()
    }
}
