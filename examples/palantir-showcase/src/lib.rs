//! The palantir widget tour. The rail and the page table are in `shell`, pages in `pages`, the look
//! in `scaffold`; the command line is the `shot` crate's.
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
mod job;
mod knob_action;
mod made_image;
mod page_states;
mod pages;
mod route;
mod scaffold;
mod shell;
mod shell_action;

use std::process::ExitCode;

use palantir::{Size, WindowConfig, WinitHost};
use shot::Program;

pub use crate::action::Action;
pub use crate::shell::{MAIN_WINDOW, Shell};

pub fn run() -> ExitCode {
    let window = WindowConfig::new("palantir showcase").with_inner_size(Size::new(1600.0, 1000.0));
    Program {
        name: env!("CARGO_PKG_NAME"),
        pages: Shell::page_labels().collect(),
        open: Shell::open,
        // Its one job is there to be seen at work.
        is_busy: |_| false,
        // The windows page shows what a pass costs.
        host: WinitHost::builder(MAIN_WINDOW)
            .window(window)
            .collect_gpu_stats(true),
    }
    .run()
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
