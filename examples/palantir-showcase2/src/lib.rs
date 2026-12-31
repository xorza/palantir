//! The palantir widget tour. The rail is in `shell`, the page table in `catalog`, pages in `home`,
//! `samples`, `demos` and `checks`, the look in `look`; the command line is the `shot` crate's.
//!
//! A library, as egui's `egui_demo_lib`: it reaches palantir's public API alone, so the tour shows
//! what an application can write.

#![expect(
    unnameable_types,
    reason = "a test names `Action` for the shell's type, and no one outside reads its cases"
)]

mod action;
mod app_state;
mod catalog;
mod checks;
pub mod cube_renderer;
mod demo_states;
mod demos;
mod dialog;
mod entry;
mod frame_counts;
mod home;
mod job;
mod look;
mod made_image;
mod page;
mod route;
mod samples;
mod shell;
mod stage;

use std::process::ExitCode;

use palantir::{Size, WindowConfig, WinitHost};
use shot::Program;

pub use crate::action::Action;
pub use crate::app_state::MAIN_WINDOW;
pub use crate::page::Page;
pub use crate::shell::Shell;

pub fn run() -> ExitCode {
    let window = WindowConfig::new("palantir showcase")
        .with_inner_size(Size::new(1600.0, 1000.0))
        .with_min_inner_size(Size::new(1000.0, 680.0));
    Program {
        name: env!("CARGO_PKG_NAME"),
        pages: Page::ALL.map(|page| catalog::entry(page).label).to_vec(),
        open: |page, assets| Shell::open(Page::ALL[page], assets),
        // The Frames page shows what a pass costs.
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
    use palantir::{Assets, ColorScheme, Configure, Palette, Panel, SizeSpec, WidgetId};

    use crate::app_state::AppState;
    use crate::catalog;
    use crate::demos::light::materials;
    use crate::job::Job;
    use crate::look::kit::Kits;
    use crate::look::tokens::M;
    use crate::page::Page;
    use crate::shell::{PAGE_GAP, Shell};

    /// One page of the tour, its body recorded as [`Shell`]'s card records it.
    #[derive(Debug)]
    pub struct PageScene {
        app: AppState,
        kits: Kits,
        scheme: ColorScheme,
        palette: Palette,
    }

    impl PageScene {
        pub fn new(page: Page, scheme: ColorScheme, palette: Palette, assets: Assets) -> Self {
            let mut app = AppState::new(page, assets);
            app.prepare();
            Self {
                app,
                kits: Kits::default(),
                scheme,
                palette,
            }
        }

        pub fn record(&self, ui: &mut Ui) {
            let k = self.kits.kit(self.scheme, &self.palette);
            Panel::vstack()
                .auto_id()
                .size(SizeSpec::FILL)
                .padding(M.space.xl)
                .gap(PAGE_GAP)
                .show(ui, |ui| {
                    (catalog::entry(self.app.route.page()).show)(ui, &self.app, k);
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
