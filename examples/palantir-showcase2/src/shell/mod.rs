//! The showcase's shell: a grouped navigation rail and a titled page card, both driven by
//! the catalog.

pub(crate) mod appearance_panel;
mod rail;
pub(crate) mod shell_action;
mod shortcuts;

use std::mem;
use std::vec;

use palantir::{
    App, Assets, BarMode, Border, Button, Chrome, Commands, Configure, Frame, InternedStr, Panel,
    Scroll, Shortcut, SizeSpec, Text, TextWrap, VAlign, Window, WindowToken, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::{AppState, SECOND_WINDOW};
use crate::catalog;
use crate::demos::respond::windows::{self, WindowsAction};
use crate::entry::{Entry, PageKind};
use crate::frame_counts::FrameCounts;
use crate::look::kit::{Kit, Kits};
use crate::look::tokens::{M, Tokens};
use crate::page::Page;
use crate::shell::shell_action::ShellAction;

/// The widest a scrolling page's content runs, so a wide window does not strand its stages on
/// the left and stretch its rows to the right.
const COL: f32 = 1040.0;

#[derive(Debug)]
pub struct Shell {
    pub(crate) app: AppState,
    kits: Kits,
}

impl Shell {
    /// The tour on `page`, its item scrolled into view, in the stock look.
    pub fn open(page: Page, assets: Assets) -> Self {
        let mut app = AppState::new(page, assets);
        app.prepare();
        Self {
            app,
            kits: Kits::default(),
        }
    }

    fn build(&self, ui: &mut Ui) {
        shortcuts::handle(ui);
        let k = self.kit(ui);

        Panel::hstack().size(SizeSpec::FILL).show(ui, |ui| {
            rail::show(ui, &self.app, k);
            self.card(ui, k);
        });

        windows::intercept(ui, k, &self.app);
    }

    /// Record `window` whole under the settings it holds, for a bench or a test that draws around
    /// it.
    pub fn show(&self, window: WindowToken, ui: &mut Ui) {
        // palantir drops winit's default macOS menu, and with it the native ⌘Q.
        ui.on_shortcut(Shortcut::ctrl('Q'), |_| {
            Action::Windows(WindowsAction::Quit)
        });
        match window {
            SECOND_WINDOW => {
                let k = self.kit(ui);
                Panel::vstack()
                    .padding(M.space.lg)
                    .gap(M.space.md)
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| windows::shared(ui, k, &self.app));
            }
            _ => self.build(ui),
        }
    }

    /// The kit of the shown scheme, over the palette the appearance built its theme from.
    fn kit(&self, ui: &Ui) -> Kit {
        let scheme = ui.color_scheme();
        self.kits.kit(scheme, self.app.appearance.palette(scheme))
    }

    /// The page, on the window's ground: its header, then its body.
    fn card(&self, ui: &mut Ui, k: Kit) {
        let entry = catalog::entry(self.app.route.page());
        if matches!(entry.kind, PageKind::Home) {
            (entry.show)(ui, &self.app, k);
            return;
        }
        Panel::vstack()
            .size(SizeSpec::FILL)
            .padding(M.space.xl)
            .gap(M.space.lg)
            .show(ui, |ui| {
                header(ui, entry, &self.app, k);
                // Keyed by page so scroll offsets don't carry over.
                match entry.kind {
                    PageKind::Home | PageKind::Sample | PageKind::Feature(_) => {
                        (entry.show)(ui, &self.app, k);
                    }
                    PageKind::Checks => {
                        Scroll::vertical()
                            .id_salt(entry.label)
                            .size(SizeSpec::FILL)
                            .bar_mode(BarMode::Overlay)
                            // Keeps the overlay bar off the page's right edge.
                            .padding((0.0, 0.0, M.space.lg, 0.0))
                            .show(ui, |ui| {
                                Panel::vstack()
                                    .size(SizeSpec::FILL_W)
                                    .max_size((COL, f32::INFINITY))
                                    .gap(PAGE_GAP)
                                    .show(ui, |ui| (entry.show)(ui, &self.app, k));
                            });
                    }
                }
            });
    }
}

impl App for Shell {
    type Action = Action;

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, Action>,
        commands: &mut Commands<Action>,
    ) {
        self.app.now = window.now();
        self.app.frames = FrameCounts::before_record(window);
        for action in actions {
            self.app.update(action, commands);
        }
        self.app.prepare();
        if mem::take(&mut self.app.route.reveal) {
            rail::reveal(commands, self.app.route.page());
        }
    }

    fn record(&self, frame: Frame<'_, Action>) {
        let window = frame.token();
        let ui = frame.begin(self.app.settings.clone());
        self.show(window, ui);
    }
}

/// The space between the parts of a scrolling page.
pub(crate) const PAGE_GAP: f32 = 2.0 * M.space.lg;

/// What the page is, where else it shows, and at the right what it answers to over where its
/// source is.
fn header(ui: &mut Ui, entry: &Entry, app: &AppState, k: Kit) {
    let t = k.t;
    let line = |salt: &'static str| {
        Panel::hstack()
            .id_salt(salt)
            .size(SizeSpec::FILL_W)
            .gap(M.space.lg)
            .child_align(VAlign::Center)
    };
    Panel::vstack()
        .id_salt(("header", entry.label))
        .size(SizeSpec::FILL_W)
        .gap(M.space.xs)
        .show(ui, |ui| {
            line("title").show(ui, |ui| {
                Text::new(entry.label)
                    .style(&t.title())
                    .size(SizeSpec::FILL_W)
                    .show(ui);
                for (idx, gesture) in entry.gestures.iter().enumerate() {
                    let label = fmt!(ui, "{gesture}");
                    keycap(ui, t, idx, label);
                }
                match entry.kind {
                    PageKind::Feature(feature) => seen_in(ui, app, k, feature.seen_in),
                    PageKind::Sample => {
                        let look = &app.appearance.quiet(ui.color_scheme()).preset;
                        let parts = Button::new().label("Show parts").style(look);
                        parts
                            .selected(app.shows_parts)
                            .show(ui)
                            .on_click(ui, |_| Action::Shell(ShellAction::ToggleParts));
                    }
                    PageKind::Home | PageKind::Checks => {}
                }
            });
            line("blurb").show(ui, |ui| {
                Text::new(entry.blurb)
                    .style(&t.dim())
                    .size(SizeSpec::FILL_W)
                    .text_wrap(TextWrap::WrapWithOverflow)
                    .show(ui);
                Text::new(entry.source.path)
                    .style(&t.mono(t.ink_faint))
                    .show(ui);
            });
        });
}

/// A way to each sample a feature is a part of.
fn seen_in(ui: &mut Ui, app: &AppState, k: Kit, samples: &[Page]) {
    if samples.is_empty() {
        return;
    }
    Panel::hstack()
        .id_salt("seen in")
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new("Seen in").style(&k.t.caption()).show(ui);
            for &sample in samples {
                let look = &app.appearance.quiet(ui.color_scheme()).preset;
                let way = Button::new()
                    .id_salt(sample)
                    .label(catalog::entry(sample).label)
                    .style(look);
                way.show(ui).on_click(ui, move |_| Action::Goto(sample));
            }
        });
}

/// A key or a gesture, filled and edged as a keyboard's cap.
fn keycap(ui: &mut Ui, t: Tokens, idx: usize, text: InternedStr) {
    let cap = Chrome::rounded(t.raised, M.radius.control)
        .with_border(Border::new(t.border, M.stroke.hairline));
    Panel::hstack()
        .id_salt(idx)
        .padding((M.space.sm, M.space.xxs))
        .chrome(cap)
        .show(ui, |ui| {
            Text::new(text).style(&t.mono(t.ink)).show(ui);
        });
}

#[cfg(test)]
mod tests;
