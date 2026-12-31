//! [`Showcase`]: what the app holds, what each [`Action`] does to it, and how its window is laid out.

use std::mem;
use std::time::Duration;
use std::vec;

use palantir::{
    App, Assets, BarMode, Commands, Configure, EditEnd, FocusPolicy, FontWeight, Frame, HAlign,
    Key, Panel, Scroll, Shortcut, ShortcutMods, SizeSpec, Sizing, Text, TextWrap, WidgetId, Window,
    WindowSettings, WindowToken,
};

use crate::bar;
use crate::look::{self, Look};
use crate::pages::{self, PAGES, Pages};
use crate::pages::{
    clip, colors, containers, controls, custom_widget, dock, effects, focus, gpu_view, gradients,
    icons, images, materials, motion, overlays, scroll, shadows, shapes, sizing, strokes, tabs,
    text, text_input, windows,
};
use crate::rail;
use crate::style;

/// What each part records into.
pub(crate) type Ui = palantir::Ui<Action>;

pub const MAIN_WINDOW: WindowToken = WindowToken(0);
pub(crate) const INSPECTOR_WINDOW: WindowToken = WindowToken(1);

/// What a person does at the app, taken ahead of the record: a case for each part of it, which has an
/// enum of its own for more than one.
#[derive(Clone, Debug)]
pub enum Action {
    /// Open the page at this place of `PAGES`.
    Open(usize),
    /// Open the page that many after the open one, of those the search finds.
    Step(Step),
    StartSearch,
    Search(String),
    EndSearch(EditEnd),
    Look(look::Edit),
    /// Put a demo's code on the clipboard.
    Copy(&'static str),
    /// Show the whole code of the demo of this title, or its first lines again.
    Unfold(&'static str),
    /// What a click on nothing does to the focus, as the focus page sets it.
    FocusPolicy(FocusPolicy),
    Controls(controls::Edit),
    Colors(colors::Edit),
    Tabs(tabs::Edit),
    Dock(dock::Edit),
    CustomWidget(custom_widget::Edit),
    Overlays(overlays::Edit),
    TextInput(text_input::Edit),
    Focus(focus::Edit),
    Sizing(sizing::Edit),
    Containers(containers::Edit),
    Text(text::Edit),
    Clip(clip::Edit),
    Scroll(scroll::Edit),
    Shapes(shapes::Edit),
    Strokes(strokes::Edit),
    Gradients(gradients::Edit),
    Shadows(shadows::Edit),
    Materials(materials::Edit),
    Effects(effects::Edit),
    Icons(icons::Edit),
    Images(images::Edit),
    Motion(motion::Edit),
    GpuView(gpu_view::Edit),
    Windows(windows::Edit),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Back,
    Forward,
}

/// The app. A record reads it, and [`Action`]s change it.
#[derive(Debug)]
pub struct Showcase {
    assets: Assets,
    /// What each window's record says of it.
    pub(crate) window: WindowSettings,
    /// An index into [`PAGES`].
    pub(crate) page: usize,
    pub(crate) search: String,
    /// The page was opened from the keyboard, so the rail scrolls to its name.
    is_name_sought: bool,
    /// The title of the demo whose code shows whole.
    pub(crate) unfolded: Option<&'static str>,
    pub(crate) look: Look,
    pub(crate) icons: bar::Icons,
    pub(crate) pages: Pages,
}

/// All that is beside the rail.
pub(crate) fn page_id() -> WidgetId {
    WidgetId::from_hash("showcase::page")
}

/// The widest a page gets, so that a line of it can still be read across.
const PAGE_WIDTH: f32 = 1280.0;
const MARGIN: f32 = 32.0;
const BAR_TOP: f32 = 16.0;
/// Where a page starts, under the bar.
const PAGE_TOP: f32 = BAR_TOP + bar::HEIGHT + 24.0;

/// How wide the demos of a page are in this window, for a drawing that has to know before the layout.
pub(crate) fn page_width(ui: &Ui) -> f32 {
    let room = ui.display().logical_size().w - rail::WIDTH - 2.0 * MARGIN;
    room.min(PAGE_WIDTH)
}

impl Showcase {
    /// The app on the page at `page`, an index into [`Self::page_names`].
    pub fn open(page: usize, mut assets: Assets) -> Self {
        let mut window = WindowSettings::default();
        Self {
            look: Look::new(&mut assets, &mut window),
            icons: bar::Icons::load(&mut assets),
            pages: Pages::load(&mut assets),
            assets,
            window,
            page,
            search: String::new(),
            is_name_sought: true,
            unfolded: None,
        }
    }

    pub fn page_names() -> impl Iterator<Item = &'static str> {
        PAGES.iter().map(|page| page.name)
    }

    /// The pages the search finds.
    pub(crate) fn found(&self) -> impl DoubleEndedIterator<Item = usize> {
        pages::found(&self.search)
    }

    fn act(&mut self, action: Action, now: Duration, commands: &mut Commands<Action>) {
        match action {
            Action::Open(page) => self.open_page(page),
            Action::Step(step) => {
                let page = match step {
                    Step::Back => self.found().rev().find(|&page| page < self.page),
                    Step::Forward => self.found().find(|&page| page > self.page),
                };
                if let Some(page) = page {
                    self.open_page(page);
                    self.is_name_sought = true;
                }
            }
            Action::StartSearch => {
                self.search.clear();
                commands.focus(bar::search_id());
            }
            Action::Search(text) => self.search = text,
            Action::EndSearch(EditEnd::Submitted) => {
                let first = self.found().next();
                if let Some(page) = first {
                    self.open_page(page);
                    self.is_name_sought = true;
                    commands.focus(rail::item_id(page));
                }
            }
            Action::EndSearch(EditEnd::Canceled) => self.search.clear(),
            Action::EndSearch(EditEnd::Blurred) => {}
            Action::Look(edit) => self.look.update(edit, &mut self.assets, &mut self.window),
            Action::Copy(code) => commands.copy_text(code),
            Action::Unfold(title) => {
                let is_open = self.unfolded == Some(title);
                self.unfolded = (!is_open).then_some(title);
            }
            Action::FocusPolicy(policy) => self.window.focus_policy = policy,
            Action::Controls(edit) => self.pages.controls.update(edit, now),
            Action::Colors(edit) => self.pages.colors.update(edit),
            Action::Tabs(edit) => self.pages.tabs.update(edit),
            Action::Dock(edit) => self.pages.dock.update(edit),
            Action::CustomWidget(edit) => self.pages.custom_widget.update(edit),
            Action::Overlays(edit) => self.pages.overlays.update(edit),
            Action::TextInput(edit) => self.pages.text_input.update(edit, commands),
            Action::Focus(edit) => self.pages.focus.update(edit, commands),
            Action::Sizing(edit) => self.pages.sizing.update(edit),
            Action::Containers(edit) => self.pages.containers.update(edit),
            Action::Text(edit) => self.pages.text.update(edit),
            Action::Clip(edit) => self.pages.clip.update(edit),
            Action::Scroll(edit) => self.pages.scroll.update(edit, commands),
            Action::Shapes(edit) => self.pages.shapes.update(edit),
            Action::Strokes(edit) => self.pages.strokes.update(edit),
            Action::Gradients(edit) => self.pages.gradients.update(edit),
            Action::Shadows(edit) => self.pages.shadows.update(edit),
            Action::Materials(edit) => self.pages.materials.update(edit),
            Action::Effects(edit) => self.pages.effects.update(edit),
            Action::Icons(edit) => self.pages.icons.update(edit),
            Action::Images(edit) => self.pages.images.update(edit, &mut self.assets),
            Action::Motion(edit) => self.pages.motion.update(edit, now),
            Action::GpuView(edit) => self.pages.gpu_view.update(edit, now),
            Action::Windows(edit) => self.pages.windows.update(edit, commands),
        }
    }

    const fn open_page(&mut self, page: usize) {
        self.page = page;
        self.unfolded = None;
        // The focus page sets another.
        self.window.focus_policy = FocusPolicy::ClearOnMiss;
    }

    /// Record the main window whole, for a test that draws around it.
    pub fn show(&self, ui: &mut Ui) {
        keys(ui);
        windows::close(ui, self);
        Panel::zstack().size(SizeSpec::FILL).show(ui, |ui| {
            style::ground(ui);
            Panel::hstack().size(SizeSpec::FILL).show(ui, |ui| {
                rail::show(ui, self);
                Panel::zstack()
                    .id(page_id())
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| {
                        self.page(ui);
                        Panel::vstack()
                            .id_salt("over the page")
                            .size((Sizing::FILL, Sizing::HUG))
                            .padding((MARGIN, BAR_TOP, MARGIN, 0.0))
                            .show(ui, |ui| bar::show(ui, self));
                    });
            });
        });
    }

    /// The second window: the values of the windows page, once more.
    fn inspector(&self, ui: &mut Ui) {
        keys(ui);
        Panel::zstack().size(SizeSpec::FILL).show(ui, |ui| {
            style::ground(ui);
            Panel::vstack()
                .size(SizeSpec::FILL)
                .padding(24.0)
                .gap(16.0)
                .show(ui, |ui| {
                    title(ui, "Inspector", "The same values as in the first window.");
                    windows::shared(ui, &self.pages.windows);
                });
        });
    }

    /// The page, which scrolls on under the bar.
    fn page(&self, ui: &mut Ui) {
        let page = &PAGES[self.page];
        Scroll::vertical()
            .id_salt(page.name)
            .size(SizeSpec::FILL)
            .bar_mode(BarMode::Overlay)
            .inset((0.0, PAGE_TOP, 0.0, 0.0))
            .show(ui, |ui| {
                Panel::vstack()
                    .size(SizeSpec::FILL_W)
                    .max_size((PAGE_WIDTH + 2.0 * MARGIN, f32::INFINITY))
                    .align(HAlign::Center)
                    .padding((MARGIN, 0.0, MARGIN, 40.0))
                    .gap(28.0)
                    .show(ui, |ui| {
                        if page.group.is_some() {
                            title(ui, page.name, page.sentence);
                        }
                        (page.show)(ui, self);
                    });
            });
    }
}

fn title(ui: &mut Ui, name: &'static str, sentence: &'static str) {
    Panel::vstack()
        .id_salt("title")
        .size(SizeSpec::FILL_W)
        .gap(6.0)
        .show(ui, |ui| {
            Text::new(name)
                .font_size(40.0)
                .weight(FontWeight::BOLD)
                .show(ui);
            Text::new(sentence)
                .font_size(16.0)
                .color(style::colors(ui).dim)
                .size(SizeSpec::FILL_W)
                .text_wrap(TextWrap::WrapWithOverflow)
                .show(ui);
        });
}

fn keys(ui: &mut Ui) {
    look::keys(ui);
    ui.on_shortcut(Shortcut::ctrl('K'), |_| Action::StartSearch);
    // On a Mac, too: palantir takes out winit's own menu, and with it the Cmd Q of the system.
    ui.on_shortcut(Shortcut::ctrl('Q'), |_| {
        Action::Windows(windows::Edit::Quit)
    });
    let is_open = ui.is_window_open(INSPECTOR_WINDOW);
    ui.on_shortcut(Shortcut::key(Key::F8), move |_| {
        windows::toggle_inspector(is_open)
    });
    for (key, step) in [(Key::ArrowUp, Step::Back), (Key::ArrowDown, Step::Forward)] {
        ui.on_shortcut(Shortcut::new(ShortcutMods::ALT, key), move |_| {
            Action::Step(step)
        });
    }
}

impl App for Showcase {
    type Action = Action;

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, Action>,
        commands: &mut Commands<Action>,
    ) {
        for action in actions {
            self.act(action, window.now(), commands);
        }
        if window.token() == MAIN_WINDOW {
            let size = window.display().system_logical_size();
            self.look.fit(size, &mut self.window);
        }
        if mem::take(&mut self.is_name_sought) {
            Scroll::reveal(commands, rail::list_id(), rail::item_id(self.page));
        }
        self.pages.gpu_view.show_at(window.now());
        self.pages.windows.follow_job();
        self.pages.images.follow_device(&mut self.assets);
    }

    fn record(&self, frame: Frame<'_, Action>) {
        let window = frame.token();
        let ui = frame.begin(self.window.clone());
        if window == INSPECTOR_WINDOW {
            self.inspector(ui);
        } else {
            self.show(ui);
        }
    }
}
