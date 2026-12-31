//! The showcase's shell: a grouped navigation rail and a titled page card, both driven by
//! [`PAGES`].

use std::{mem, vec};

use palantir::{
    Align, App, Assets, BarMode, Block, Border, Button, ButtonTheme, Checkbox, Chrome, Commands,
    Configure, FontFamily, Frame, Justify, Key, OpenEdit, Palette, Panel, PopupTrigger, Scroll,
    Sense, Separator, Shortcut, ShortcutMods, SizeSpec, Sizing, Text, TextEdit, TextWrap, Tooltip,
    UserScale, VAlign, Vsync, WidgetId, WidgetsTheme, Window, WindowSettings, WindowToken, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::appearance::{Appearance, AppearanceAction, SEEDS};
use crate::pages;
use crate::pages::windows::WindowsAction;
use crate::route::Step;
use crate::scaffold::PAGE_GAP;
use crate::scaffold::chip::Chip;
use crate::scaffold::kit::{Kit, Kits};
use crate::scaffold::rail;
use crate::scaffold::rail::Navigation;
use crate::scaffold::tokens::M;
use crate::scaffold::tokens::{MEASURE, Tokens};
use crate::shell_action::{Overlay, Rescale, ShellAction};

pub const MAIN_WINDOW: WindowToken = WindowToken(0);
/// Optional second window mirroring the windows page's counter.
pub(crate) const INSPECTOR_WINDOW: WindowToken = WindowToken(1);

/// Close the inspector that is up as `open` says, or open it.
pub(crate) const fn toggle_inspector(open: bool) -> Action {
    Action::Windows(if open {
        WindowsAction::CloseInspector
    } else {
        WindowsAction::OpenInspector
    })
}

/// The rail's search field, which Ctrl+K focuses.
pub(crate) const SEARCH: &str = "showcase::rail::search";
/// The page beside the rail, which a page wider than its room pushes past the window's edge.
const CARD: &str = "showcase::card";
/// The rail's scrolling list, which an item scrolls into view in.
const LIST: &str = "showcase::rail::list";
/// The widest a scrolling page's content runs, so a wide window does not strand its stages on
/// the left and stretch its rows to the right.
const COL: f32 = 1040.0;
/// The edge of an accent swatch in the rail's footer.
const SWATCH: f32 = 20.0;

/// A navigation rail heading; pages of one group are adjacent in [`PAGES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Widgets,
    Input,
    Layout,
    Paint,
    Runtime,
}

impl Group {
    const fn heading(self) -> &'static str {
        match self {
            Self::Widgets => "WIDGETS",
            Self::Input => "INPUT",
            Self::Layout => "LAYOUT",
            Self::Paint => "PAINT",
            Self::Runtime => "RUNTIME",
        }
    }
}

/// How the shell hosts a page's body.
#[derive(Clone, Copy, Debug)]
enum Flow {
    /// Wrapped in a vertical `Scroll`, so it may exceed the window. The default.
    Scroll,
    /// Handed the card's leftover height, for pages whose demo is a viewport.
    Fill,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Page {
    group: Group,
    label: &'static str,
    blurb: &'static str,
    /// Keys and gestures the page answers to, shown as keycaps.
    keys: &'static [&'static str],
    flow: Flow,
    /// The page's file, from the repository's root.
    source: &'static str,
    /// Every page takes the app state; pages that ignore it take `_`.
    build: fn(&mut Ui, &AppState, Kit),
}

impl Page {
    /// Whether `query` finds this page: in its label or its blurb, ignoring ASCII case; an
    /// empty query finds every page.
    pub(crate) fn matches(&self, query: &str) -> bool {
        contains_ignoring_case(self.label, query) || contains_ignoring_case(self.blurb, query)
    }

    pub(crate) fn item_id(&self) -> WidgetId {
        WidgetId::from_hash(("showcase::rail", self.label))
    }

    /// What the page is, the keys it answers to, and where its source is; no keys row for none.
    fn header(&self, ui: &mut Ui, t: Tokens) {
        Panel::vstack()
            .id_salt(("header", self.label))
            .size(SizeSpec::FILL_W)
            .gap(M.space.sm)
            .show(ui, |ui| {
                Text::new(self.label).style(&t.title()).show(ui);
                Text::new(self.blurb)
                    .style(&t.dim())
                    .size(SizeSpec::FILL_W)
                    .max_size((MEASURE, f32::INFINITY))
                    .text_wrap(TextWrap::WrapWithOverflow)
                    .show(ui);
                if !self.keys.is_empty() {
                    Panel::wrap_hstack()
                        .id_salt("keys")
                        .size(SizeSpec::FILL_W)
                        .gap(M.space.xs)
                        .line_gap(M.space.xs)
                        .child_align(VAlign::Center)
                        .show(ui, |ui| {
                            Text::new("keys")
                                .style(&t.caption())
                                .margin((0.0, 0.0, M.space.xxs, 0.0))
                                .show(ui);
                            for &key in self.keys {
                                Chip::Key.show(ui, t, key);
                            }
                        });
                }
                Text::new(self.source)
                    .id_salt("source")
                    .style(&t.mono(t.ink_faint))
                    .show(ui);
            });
    }
}

/// Whether `needle` is in `haystack`, ASCII letters compared ignoring case and every other byte
/// as it is, so a query allocates nothing; every text holds the empty needle.
fn contains_ignoring_case(haystack: &str, needle: &str) -> bool {
    needle.is_empty()
        || haystack
            .as_bytes()
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

/// A page's file, from the repository's root, spelled from its module, which the expansion names,
/// so a renamed module breaks the build rather than the header.
macro_rules! source {
    ($module:ident) => {{
        let _ = pages::$module::build;
        concat!(
            "examples/palantir-showcase/src/pages/",
            stringify!($module),
            ".rs"
        )
    }};
    (mod $module:ident) => {{
        let _ = pages::$module::build;
        concat!(
            "examples/palantir-showcase/src/pages/",
            stringify!($module),
            "/mod.rs"
        )
    }};
}

pub(crate) const PAGES: &[Page] = &[
    Page {
        group: Group::Widgets,
        label: "Controls",
        blurb: "Form controls wired together, button themes, and disclosure sections.",
        keys: &["click", "drag", "Space", "←→"],
        flow: Flow::Scroll,
        source: source!(controls),
        build: |ui, app, k| pages::controls::build(ui, k, app),
    },
    Page {
        group: Group::Widgets,
        label: "Colors",
        blurb: "The color picker, its parts on their own, and the chip that opens it.",
        keys: &["drag", "Esc"],
        flow: Flow::Scroll,
        source: source!(colors),
        build: |ui, app, k| pages::colors::build(ui, k, app),
    },
    Page {
        group: Group::Widgets,
        label: "Tabs",
        blurb: "A page view bound to an index, the chip strip on its own, and overflow.",
        keys: &["←→", "Home", "End", "Ctrl+Tab", "wheel"],
        flow: Flow::Scroll,
        source: source!(tabs),
        build: |ui, app, k| pages::tabs::build(ui, k, app),
    },
    Page {
        group: Group::Widgets,
        label: "Dock",
        blurb: "Tabbed panes that split, join and resize by drag.",
        keys: &["drag chip", "drag divider", "right-click"],
        flow: Flow::Fill,
        source: source!(dock),
        build: |ui, app, k| pages::dock::build(ui, k, app),
    },
    Page {
        group: Group::Widgets,
        label: "Custom widget",
        blurb: "A widget and two panels written against the public authoring API and nothing else.",
        keys: &["click", "Tab", "↑↓"],
        flow: Flow::Scroll,
        source: source!(custom_widget),
        build: |ui, app, k| pages::custom_widget::build(ui, k, app),
    },
    Page {
        group: Group::Widgets,
        label: "Overlays",
        blurb: "Popups, anchors, a modal, tooltips, context menus and a menu bar, above the main tree.",
        keys: &["click", "hover", "right-click", "Esc"],
        flow: Flow::Scroll,
        source: source!(overlays),
        build: |ui, app, k| pages::overlays::build(ui, k, app),
    },
    Page {
        group: Group::Input,
        label: "Text input",
        blurb: "Single- and multi-line editors, the edges they report, and IME composition.",
        keys: &["type", "Enter", "Esc", "Shift+arrows", "IME"],
        flow: Flow::Scroll,
        source: source!(text_input),
        build: |ui, app, k| pages::text_input::build(ui, k, app),
    },
    Page {
        group: Group::Input,
        label: "Focus & keyboard",
        blurb: "Tab traversal, the focus ring, arrow groups, and focus that stays inside an overlay.",
        keys: &["Tab", "Shift+Tab", "←→↑↓", "Enter", "Space", "Esc"],
        flow: Flow::Scroll,
        source: source!(focus),
        build: |ui, app, k| pages::focus::build(ui, k, app),
    },
    Page {
        group: Group::Layout,
        label: "Sizing & spacing",
        blurb: "Sizing, justification, alignment, padding, margin, gap and visibility.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(sizing),
        build: |ui, app, k| pages::sizing::build(ui, k, app),
    },
    Page {
        group: Group::Layout,
        label: "Containers",
        blurb: "Stacks, wrapping flow, and grid tracks.",
        keys: &["drag", "resize window"],
        flow: Flow::Scroll,
        source: source!(containers),
        build: |ui, app, k| pages::containers::build(ui, k, app),
    },
    Page {
        group: Group::Layout,
        label: "Text",
        blurb: "Wrapping, and text inside Hug and Fill layouts.",
        keys: &["drag"],
        flow: Flow::Scroll,
        source: source!(text),
        build: |ui, app, k| pages::text::build(ui, k, app),
    },
    Page {
        group: Group::Layout,
        label: "Clip & transform",
        blurb: "Clip modes against an overflowing child, and transforms on whole subtrees.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(clip),
        build: |ui, app, k| pages::clip::build(ui, k, app),
    },
    Page {
        group: Group::Layout,
        label: "Scroll & zoom",
        blurb: "Scroll viewports on three axes in resizable splitter panes; the two-axis one zooms \
                about the pointer.",
        keys: &[
            "wheel",
            "Ctrl+wheel",
            "pinch",
            "drag bar",
            "double-click bar",
        ],
        flow: Flow::Fill,
        source: source!(scroll),
        build: |ui, app, k| pages::scroll::build(ui, k, app),
    },
    Page {
        group: Group::Paint,
        label: "Shapes",
        blurb: "SDF triangles and raw meshes.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(shapes),
        build: |ui, app, k| pages::shapes::build(ui, k, app),
    },
    Page {
        group: Group::Paint,
        label: "Strokes",
        blurb: "Lines, polylines, béziers and arcs: widths, joins, caps and color.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(strokes),
        build: |ui, app, k| pages::strokes::build(ui, k, app),
    },
    Page {
        group: Group::Paint,
        label: "Gradients",
        blurb: "Linear, radial and conic brushes, spread modes and interpolation spaces.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(gradients),
        build: |ui, app, k| pages::gradients::build(ui, k, app),
    },
    Page {
        group: Group::Paint,
        label: "Shadows",
        blurb: "Drop and inset shadows, as shapes and as widget chrome.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(shadows),
        build: |ui, app, k| pages::shadows::build(ui, k, app),
    },
    Page {
        group: Group::Paint,
        label: "Materials",
        blurb: "Materials: blur, frosted glass and glass, palantir's stock backdrop effects, on shapes and chrome.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(materials),
        build: |ui, app, k| pages::materials::build(ui, k, app),
    },
    Page {
        group: Group::Paint,
        label: "Effects",
        blurb: "App-written WGSL effects: a background, press ripples, a ring and water.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(mod effects),
        build: |ui, _, k| pages::effects::build(ui, k),
    },
    Page {
        group: Group::Paint,
        label: "Icons",
        blurb: "SVG icons rasterized at the exact physical size they land on.",
        keys: &["Ctrl +", "Ctrl −"],
        flow: Flow::Scroll,
        source: source!(icons),
        build: |ui, app, k| pages::icons::build(ui, k, app),
    },
    Page {
        group: Group::Paint,
        label: "Images",
        blurb: "Fit modes, tint, tiling, and sampling under magnification and minification.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(images),
        build: |ui, app, k| pages::images::build(ui, k, app),
    },
    Page {
        group: Group::Runtime,
        label: "Motion",
        blurb: "Easing curves, and drag handling with no tracking code.",
        keys: &["click", "drag"],
        flow: Flow::Scroll,
        source: source!(motion),
        build: |ui, app, k| pages::motion::build(ui, k, app),
    },
    Page {
        group: Group::Runtime,
        label: "GPU view",
        blurb: "Raw wgpu inside a widget, composited as an ordinary image.",
        keys: &["drag"],
        flow: Flow::Fill,
        source: source!(gpu_view),
        build: |ui, app, k| pages::gpu_view::build(ui, k, app),
    },
    Page {
        group: Group::Runtime,
        label: "App & windows",
        blurb: "App state passed through the record closure, a second OS window that shares it, \
                and a window close the app can veto.",
        keys: &["F8", "close window"],
        flow: Flow::Scroll,
        source: source!(windows),
        build: |ui, app, k| pages::windows::build(ui, k, app),
    },
];

#[derive(Debug)]
pub struct Shell {
    pub(crate) app: AppState,
    kits: Kits,
}

impl Shell {
    pub const PAGE_COUNT: usize = PAGES.len();

    /// The tour on the page at `page`, an index into `Self::page_labels`, its item scrolled into
    /// view, in the stock look.
    pub fn open(page: usize, assets: Assets) -> Self {
        debug_assert!(page < PAGES.len(), "page {page} of {}", PAGES.len());
        let mut shell = Self {
            app: AppState::new(page, assets),
            kits: Kits::default(),
        };
        shell.app.refresh();
        shell
    }

    pub(crate) fn page_idx(label: &str) -> Option<usize> {
        PAGES
            .iter()
            .position(|page| page.label.eq_ignore_ascii_case(label))
    }

    pub(crate) fn page_labels() -> impl Iterator<Item = &'static str> {
        PAGES.iter().map(|page| page.label)
    }

    fn build(&self, ui: &mut Ui) {
        handle_shortcuts(ui);
        let k = self.kit(ui);

        Panel::hstack().size(SizeSpec::FILL).show(ui, |ui| {
            self.rail(ui, k);
            self.card(ui, k);
        });

        pages::windows::intercept(ui, k, &self.app);
    }

    /// The kit of the shown scheme, over the palette the appearance built its theme from.
    fn kit(&self, ui: &Ui) -> Kit {
        let scheme = ui.color_scheme();
        self.kits.kit(scheme, self.app.appearance.palette(scheme))
    }

    /// The navigation rail: brand, search, the grouped pages it finds, and the appearance footer.
    fn rail(&self, ui: &mut Ui, k: Kit) {
        let navigation = Navigation::new(&ui.theme_part(), k.t);
        let list = rail::list(WidgetId::from_hash(LIST));
        rail::show(ui, k.t, |ui| {
            rail::brand(ui, k.t, "palantir", "widget tour");
            rail::block(ui, |ui| self.search(ui));
            list.show(ui, |ui| self.items(ui, k, &navigation));
            rail::block(ui, |ui| self.footer(ui, k));
        });
    }

    /// The search field: Enter opens the first page it finds and hands focus to its item, so
    /// the arrows walk the found list and Alt+arrows the pages, which the field would keep;
    /// Escape empties it.
    fn search(&self, ui: &mut Ui) {
        TextEdit::new(&self.app.route.query)
            .id(WidgetId::from_hash(SEARCH))
            .placeholder("Search pages  Ctrl+K")
            .size(SizeSpec::FILL_W)
            .show(ui)
            .on_change(ui, |query| Action::Shell(ShellAction::Find(query)))
            .on_end(ui, |end| Action::Shell(ShellAction::EndSearch(end)));
    }

    fn items(&self, ui: &mut Ui, k: Kit, navigation: &Navigation) {
        let mut group = None;
        for (idx, page) in PAGES.iter().enumerate() {
            if !page.matches(&self.app.route.query) {
                continue;
            }
            if group != Some(page.group) {
                group_heading(ui, k, page.group, group.is_none());
                group = Some(page.group);
            }
            navigation
                .item(ui, page.item_id(), page.label, idx == self.app.route.active)
                .on_click(ui, move |_| Action::Shell(ShellAction::Open(idx)));
        }
        if group.is_none() {
            Text::new("No page matches")
                .style(&k.t.caption())
                .margin((rail::INSET, 0.0, 0.0, 0.0))
                .show(ui);
        }
    }

    /// The tour's preferences, the accent and the UI scale, and the diagnostics behind one button.
    fn footer(&self, ui: &mut Ui, k: Kit) {
        Separator::horizontal().show(ui);
        rail::label(ui, k.t, "APPEARANCE");
        let AppState {
            settings,
            appearance,
            scheme_icons,
            ..
        } = &self.app;
        rail::preferences(ui, k.t, settings.preferences, scheme_icons);
        accent_row(ui, k, appearance);
        ui_scale_row(ui, k, settings.user_scale);
        diagnostics(ui, settings);
    }

    /// The body of the page at `page`, as its card records it.
    pub(crate) fn page_body(page: usize, ui: &mut Ui, app: &AppState, k: Kit) {
        (PAGES[page].build)(ui, app, k);
    }

    /// The page, on the window's ground: its header, a rule, then the active page's body.
    fn card(&self, ui: &mut Ui, k: Kit) {
        let active = self.app.route.active;
        let page = PAGES[self.app.route.active];
        Panel::vstack()
            .id(WidgetId::from_hash(CARD))
            .size(SizeSpec::FILL)
            .padding((M.space.xl, M.space.xl, M.space.sm, M.space.lg))
            .gap(M.space.xl)
            .show(ui, |ui| {
                page.header(ui, k.t);
                Separator::horizontal().show(ui);
                // Keyed by page so scroll offsets don't carry over.
                match page.flow {
                    Flow::Scroll => {
                        Scroll::vertical()
                            .id_salt(page.label)
                            .size(SizeSpec::FILL)
                            .bar_mode(BarMode::Overlay)
                            // Keeps the overlay bar off the page's right edge.
                            .padding((0.0, 0.0, M.space.lg, 0.0))
                            .show(ui, |ui| {
                                Panel::vstack()
                                    .size(SizeSpec::FILL_W)
                                    .max_size((COL, f32::INFINITY))
                                    .gap(PAGE_GAP)
                                    .show(ui, |ui| Self::page_body(active, ui, &self.app, k));
                            });
                    }
                    Flow::Fill => {
                        Panel::vstack()
                            .id_salt(page.label)
                            .size(SizeSpec::FILL)
                            .padding((0.0, 0.0, M.space.lg, 0.0))
                            .gap(PAGE_GAP)
                            .show(ui, |ui| Self::page_body(active, ui, &self.app, k));
                    }
                }
            });
    }

    /// Record `window` whole under the settings it holds, for a bench or a test that draws around
    /// it.
    pub fn show(&self, window: WindowToken, ui: &mut Ui) {
        // palantir drops winit's default macOS menu, and with it the native ⌘Q.
        ui.on_shortcut(Shortcut::ctrl('Q'), |_| {
            Action::Windows(WindowsAction::Quit)
        });
        match window {
            INSPECTOR_WINDOW => {
                let k = self.kit(ui);
                Panel::vstack()
                    .padding(M.space.lg)
                    .gap(M.space.md)
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| pages::windows::shared(ui, k, &self.app));
            }
            _ => self.build(ui),
        }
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
        for action in actions {
            self.app.update(action, commands);
        }
        self.app.refresh();
        if mem::take(&mut self.app.route.reveal) {
            let item = PAGES[self.app.route.active].item_id();
            Scroll::reveal(commands, WidgetId::from_hash(LIST), item);
        }
    }

    fn record(&self, frame: Frame<'_, Action>) {
        let window = frame.token();
        let ui = frame.begin(self.app.settings.clone());
        self.show(window, ui);
    }
}

/// A group's heading, on the items' text column; the first sits closer to the search above it.
fn group_heading(ui: &mut Ui, k: Kit, group: Group, first: bool) {
    let top = if first { M.space.xs } else { M.space.lg };
    Text::new(group.heading())
        .id_salt(group.heading())
        .style(&k.t.heading())
        .margin((rail::INSET, top, 0.0, M.space.xs))
        .show(ui);
}

/// The stock accent, then each seed of [`SEEDS`], as the shown scheme solves it; the one in use
/// is ringed in the ink.
fn accent_row(ui: &mut Ui, k: Kit, look: &Appearance) {
    let scheme = ui.color_scheme();
    let cur = look.seed();
    Panel::hstack()
        .id_salt("accents")
        .size(SizeSpec::FILL_W)
        .justify(Justify::SpaceBetween)
        .show(ui, |ui| {
            let stock = (None, Palette::stock(scheme).accent);
            let seeds = SEEDS
                .iter()
                .zip(look.seed_accents(scheme))
                .map(|(&seed, &accent)| (Some(seed), accent));
            for (idx, (seed, accent)) in [stock].into_iter().chain(seeds).enumerate() {
                let ring = if seed == cur {
                    Border::new(k.t.ink, M.stroke.line)
                } else {
                    Border::NONE
                };
                Block::new()
                    .id(accent_id(idx))
                    .size(SWATCH)
                    .sense(Sense::CLICK)
                    .focusable(true)
                    .chrome(Chrome::rounded(accent, SWATCH / 2.0).with_border(ring))
                    .show(ui)
                    .on_click(ui, move |_| {
                        Action::Appearance(AppearanceAction::SetSeed(seed))
                    });
            }
        });
}

/// The id of the accent swatch at `idx`: the stock accent, then each seed of [`SEEDS`].
fn accent_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::rail::accent", idx))
}

/// The UI-scale stepper: `−  100%  +`. The readout only reads: a scrubbable value would
/// re-lay-out under the pointer mid-drag.
fn ui_scale_row(ui: &mut Ui, k: Kit, scale: UserScale) {
    let theme = ui.theme_part::<WidgetsTheme>();
    let title = &theme.menu_bar.title;
    let step = ButtonTheme {
        selected: title.unselected.clone(),
        ..title.clone()
    };
    Panel::hstack()
        .id_salt("ui scale")
        .size(SizeSpec::FILL_W)
        .gap(M.space.xs)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new("UI scale")
                .style(&k.t.caption())
                .margin((rail::INSET, 0.0, 0.0, 0.0))
                .size(SizeSpec::FILL_W)
                .show(ui);
            Button::new()
                .style(&step)
                .label("−")
                .show(ui)
                .on_click(ui, |_| Action::Shell(ShellAction::Rescale(Rescale::Down)));
            // Fixed width, mono: the readout's width changes between 90% and 100%.
            Text::new(fmt!(ui, "{}%", scale.percent()))
                .family(FontFamily::MONO)
                .font_size(M.text.caption)
                .size((34.0, Sizing::HUG))
                .text_align(Align::CENTER)
                .show(ui);
            let up = Button::new()
                .style(&step)
                .label("+")
                .show(ui)
                .on_click(ui, |_| Action::Shell(ShellAction::Rescale(Rescale::Up)));
            Tooltip::on(&up, "UI scale — Ctrl +/− · Ctrl 0 resets").show(ui);
        });
}

/// The debug overlays: the label of each one's switch, the key it mirrors, and what both flip.
const DIAGNOSTICS: [(&str, Key, Overlay); 3] = [
    ("damage rects  F12", Key::F12, Overlay::DamageRects),
    ("dim undamaged  F10", Key::F10, Overlay::DimUndamaged),
    ("frame stats  F9", Key::F9, Overlay::FrameStats),
];

/// The debug overlays and vsync, behind one button, each switch mirroring its key.
fn diagnostics(ui: &mut Ui, settings: &WindowSettings) {
    let trigger = Button::new()
        .id_salt("diagnostics")
        .label("Diagnostics ▾")
        .size(SizeSpec::FILL_W)
        .show(ui);
    PopupTrigger::on(&trigger)
        .padding(M.space.md)
        .gap(M.space.sm)
        .show(ui, |ui| {
            for (label, _, overlay) in DIAGNOSTICS {
                Checkbox::new(overlay.is_on(settings.debug_overlay))
                    .id_salt(label)
                    .label(label)
                    .show(ui)
                    .on_change(ui, move |_| {
                        Action::Shell(ShellAction::ToggleOverlay(overlay))
                    });
            }
            // Turning vsync off shows in `frame stats` as the rate leaving the refresh cap.
            Checkbox::new(settings.vsync == Vsync::On)
                .label("vsync")
                .show(ui)
                .on_change(ui, |on| {
                    let vsync = if on { Vsync::On } else { Vsync::Off };
                    Action::Shell(ShellAction::SetVsync(vsync))
                });
        });
}

/// The main window's chords: Ctrl+K starts a new search, empty and focused; Alt+↑ and Alt+↓ step
/// through the pages the search finds, as Storybook binds them; F8 mirrors the inspector button,
/// F9, F10 and F12 the diagnostics switches, and Ctrl+`-`, `=` and `0` the UI-scale stepper.
fn handle_shortcuts(ui: &mut Ui) {
    ui.on_shortcut(Shortcut::ctrl('K'), |_| Action::Shell(ShellAction::Search));
    for (key, step) in [(Key::ArrowUp, Step::Back), (Key::ArrowDown, Step::Forward)] {
        ui.on_shortcut(Shortcut::new(ShortcutMods::ALT, key), move |_| {
            Action::Shell(ShellAction::Step(step))
        });
    }
    let inspecting = ui.is_window_open(INSPECTOR_WINDOW);
    ui.on_shortcut(Key::F8, move |_| toggle_inspector(inspecting));
    for (_, key, overlay) in DIAGNOSTICS {
        ui.on_shortcut_with(key, OpenEdit::Keep, move |_| {
            Action::Shell(ShellAction::ToggleOverlay(overlay))
        });
    }

    // Browser bindings. Ctrl+plus is three presses by layout (`=` on US, `+` on
    // German, shifted `+`), and `Shortcut::matches` compares modifiers exactly,
    // so each needs its own binding.
    let shifted = Shortcut::new(ShortcutMods::CTRL | ShortcutMods::SHIFT, Key::Char('+'));
    for (shortcut, rescale) in [
        (Shortcut::ctrl('='), Rescale::Up),
        (Shortcut::ctrl('+'), Rescale::Up),
        (shifted, Rescale::Up),
        (Shortcut::ctrl('-'), Rescale::Down),
        (Shortcut::ctrl('0'), Rescale::Reset),
    ] {
        ui.on_shortcut_with(shortcut, OpenEdit::Keep, move |_| {
            Action::Shell(ShellAction::Rescale(rescale))
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use crate::app_state::AppState;
    use std::path::Path;

    use palantir::glam::UVec2;
    use palantir::{
        AgentWindow, ColorScheme, Harness, Key, Locator, Preference, Reduction, Scroll, Shortcut,
        ShortcutMods, UiPreferences, WidgetId,
    };

    use crate::appearance::{SEEDS, accent_for};
    use crate::shell::{CARD, LIST, PAGES, SEARCH, Shell, accent_id};

    /// Every page's source is a file of the repository, so the header names no file that is gone.
    #[test]
    fn the_sources_name_real_files() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("the crate sits in the repository");
        for page in PAGES {
            assert!(root.join(page.source).is_file(), "{}", page.source);
        }
    }

    /// A query finds a page by its label or blurb, ASCII case ignored: "WINDOW" finds App &
    /// windows, "MESH" Shapes by "meshes", "béz" Strokes' "béziers"; the empty query finds all.
    #[test]
    fn a_query_finds_pages_by_label_or_blurb() {
        let found = |query: &str| -> Vec<&str> {
            PAGES
                .iter()
                .filter(|page| page.matches(query))
                .map(|page| page.label)
                .collect()
        };
        assert_eq!(found("").len(), PAGES.len());
        assert_eq!(found("WINDOW"), ["App & windows"]);
        assert_eq!(found("MESH"), ["Shapes"]);
        assert_eq!(found("grad"), ["Gradients"]);
        assert_eq!(found("béz"), ["Strokes"]);
        assert_eq!(found("BÉZ"), Vec::<&str>::new(), "only ASCII letters fold");
        assert_eq!(found("no such page"), Vec::<&str>::new());
    }

    /// The card of each page ends at the window's edge in a window 1000 px wide, and in one 1 px
    /// either side of where a page of two columns stacks them: with the rail and the insets taking
    /// 360 px, at 704 + 360 = 1064.
    #[test]
    fn no_page_runs_past_a_window_of_1000_px() {
        for (page, tour) in PAGES.iter().enumerate() {
            for width in [1000, 1063, 1064] {
                let mut h = Harness::builder(UVec2::new(width, 800)).actions().build();
                let mut shell = Shell::open(page, h.assets());
                h.session(&mut shell).settle().expect("the frames settle");
                let card = h
                    .window()
                    .layout_rect(WidgetId::from_hash(CARD))
                    .expect("the page shows");
                assert_eq!(
                    card.min.x + card.size.w,
                    width as f32,
                    "{} at {width}",
                    tour.label
                );
            }
        }
    }

    /// The right column of Controls, which holds the "accent" button, stands beside the left one,
    /// which ends in "Apply", until the row is under 704 px, and then under it. It comes back as
    /// the window widens.
    #[test]
    fn two_columns_stack_in_a_narrow_window() {
        let page = Shell::page_idx("Controls").expect("the tour has the page");
        let mut h = Harness::builder(UVec2::new(1064, 1600)).actions().build();
        let mut shell = Shell::open(page, h.assets());
        for (width, stacked) in [(1064, false), (1063, true), (1064, false)] {
            h.resize(UVec2::new(width, 1600));
            h.session(&mut shell).settle().expect("the frames settle");
            let widgets = h.widgets(None);
            let [apply, accent] = ["Apply", "accent"].map(|text| {
                let button = widgets.iter().find(|widget| widget.text == text);
                button.expect("the button shows").rect
            });
            assert_eq!(accent.min.y > apply.min.y, stacked, "{width}");
            assert_eq!(accent.min.x > apply.min.x, !stacked, "{width}");
        }
    }

    fn label(shell: &Shell) -> &'static str {
        PAGES[shell.app.route.active].label
    }

    /// Ctrl+K starts a search; typing narrows the pages Alt+↑ and Alt+↓ step through, which stop
    /// at either end; Enter opens the first found; Escape empties the search.
    #[test]
    fn the_keyboard_searches_and_steps_through_the_pages() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(0, h.assets());
        let settle = |h: &mut Harness<Action>, shell: &mut Shell| {
            h.session(shell).settle().expect("the frames settle");
        };
        settle(&mut h, &mut shell);
        let alt = |key| Shortcut::new(ShortcutMods::ALT, key);

        h.key(alt(Key::ArrowDown));
        settle(&mut h, &mut shell);
        assert_eq!(label(&shell), "Colors");
        h.key(alt(Key::ArrowUp));
        h.key(alt(Key::ArrowUp));
        settle(&mut h, &mut shell);
        assert_eq!(label(&shell), "Controls", "nothing before the first page");

        h.key(Shortcut::ctrl('K'));
        settle(&mut h, &mut shell);
        assert_eq!(h.window().focused(), Some(WidgetId::from_hash(SEARCH)));
        h.type_text("image");
        h.key(Key::Enter);
        settle(&mut h, &mut shell);
        assert_eq!(label(&shell), "Images", "Enter opens the first page found");
        assert_eq!(
            h.window().focused(),
            Some(PAGES[Shell::page_idx("Images").unwrap()].item_id()),
            "and focuses its item"
        );
        h.key(alt(Key::ArrowDown));
        settle(&mut h, &mut shell);
        assert_eq!(label(&shell), "GPU view", "the next found, past the rest");
        h.key(alt(Key::ArrowDown));
        settle(&mut h, &mut shell);
        assert_eq!(label(&shell), "GPU view", "nothing past the last found");

        h.key(Shortcut::ctrl('K'));
        settle(&mut h, &mut shell);
        assert_eq!(
            h.window().focused(),
            Some(WidgetId::from_hash(SEARCH)),
            "Ctrl+K from the list"
        );
        assert_eq!(shell.app.route.query, "", "a new search");
        h.type_text("grad");
        settle(&mut h, &mut shell);
        h.key(Key::Escape);
        settle(&mut h, &mut shell);
        assert_eq!(shell.app.route.query, "");
    }

    /// The tour opens on its own picks, each preference row sets only its own, and the arrows
    /// step within one track.
    #[test]
    fn a_pressed_segment_sets_its_rows_preference() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(0, h.assets());
        h.session(&mut shell).settle().expect("the frames settle");
        let preferences = |shell: &Shell| shell.app.settings.preferences;
        assert_eq!(
            preferences(&shell),
            AppState::PREFERENCES,
            "the tour's picks"
        );

        h.click("Dark");
        h.session(&mut shell).settle().expect("the frames settle");
        // "Less" is on the motion row, then the transparency row.
        h.click(Locator::from("Less").nth(1));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            preferences(&shell),
            UiPreferences {
                scheme: Preference::Fixed(ColorScheme::Dark),
                transparency: Preference::Fixed(Reduction::Reduced),
                ..AppState::PREFERENCES
            }
        );

        // The motion row's "Full", then one arrow right, which moves the pick to its "Less".
        h.click(Locator::from("Full").nth(0));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            preferences(&shell).motion,
            Preference::Fixed(Reduction::Unreduced)
        );
        h.key(Key::ArrowRight);
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            preferences(&shell),
            UiPreferences {
                scheme: Preference::Fixed(ColorScheme::Dark),
                motion: Preference::Fixed(Reduction::Reduced),
                transparency: Preference::Fixed(Reduction::Reduced),
                ..AppState::PREFERENCES
            }
        );

        // The frame rate row's "Less", then the power row's.
        for row in [3, 2] {
            h.click(Locator::from("Less").nth(row));
            h.session(&mut shell).settle().expect("the frames settle");
            assert_eq!(
                preferences(&shell),
                UiPreferences {
                    scheme: Preference::Fixed(ColorScheme::Dark),
                    motion: Preference::Fixed(Reduction::Reduced),
                    transparency: Preference::Fixed(Reduction::Reduced),
                    power: if row == 2 {
                        Preference::Fixed(Reduction::Reduced)
                    } else {
                        AppState::PREFERENCES.power
                    },
                    frame_rate: Preference::Fixed(Reduction::Reduced),
                }
            );
        }
    }

    /// A click on an accent swatch builds the theme with no other input: the ring the theme draws
    /// takes the seed as the shown scheme solves it.
    #[test]
    fn a_picked_accent_reaches_the_theme() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(0, h.assets());
        h.session(&mut shell).settle().expect("the frames settle");
        h.click(accent_id(1));
        h.session(&mut shell).settle().expect("the frames settle");
        let scheme = h.window().color_scheme();
        assert_eq!(shell.app.appearance.seed(), Some(SEEDS[0]));
        assert_eq!(
            h.window().theme().focus_ring.color,
            accent_for(SEEDS[0], scheme)
        );
    }

    /// A scheme pick blends in, on a fresh tour, whose first build snapped, and after a live edit:
    /// the frame that adopts the scheme does not yet show its theme, and the frames settle on it.
    #[test]
    fn a_scheme_pick_blends_after_an_edit() {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(0, h.assets());
        h.session(&mut shell).settle().expect("the frames settle");
        let pick_the_other_scheme = |h: &mut Harness<Action>, shell: &mut Shell| {
            let (target, label) = match h.window().color_scheme() {
                ColorScheme::Light => (ColorScheme::Dark, "Dark"),
                ColorScheme::Dark => (ColorScheme::Light, "Light"),
            };
            h.click(label);
            // The click is delivered on one frame, and the next adopts the scheme.
            h.frame_app(shell);
            h.frame_app(shell);
            assert_eq!(h.window().color_scheme(), target);
            assert_ne!(
                h.window().shown_theme(),
                h.window().scheme_theme(target),
                "{label} blends in",
            );
            h.session(shell).settle().expect("the frames settle");
            assert_eq!(h.window().shown_theme(), h.window().scheme_theme(target));
        };
        pick_the_other_scheme(&mut h, &mut shell);

        shell.app.appearance.set_ring_width(4.0);
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(h.window().theme().focus_ring.width, 4.0);
        pick_the_other_scheme(&mut h, &mut shell);
    }

    /// A page opened from the keyboard far down the list scrolls its item into view: on a short
    /// window the last item starts out of view, and after Alt+↓ steps onto it the list has moved
    /// so the whole 28 px item shows.
    #[test]
    fn a_page_opened_from_the_keyboard_scrolls_into_view() {
        let mut h = Harness::builder(UVec2::new(1280, 480))
            .mono()
            .actions()
            .build();
        let last = PAGES.len() - 1;
        let mut shell = Shell::open(last - 1, h.assets());
        h.session(&mut shell).settle().expect("the frames settle");
        let item = PAGES[last].item_id();
        let list = WidgetId::from_hash(LIST);
        let shown =
            |h: &mut Harness<Action>| h.shown().response_for(item).rect.map(|rect| rect.size.h);
        assert_ne!(
            shown(&mut h),
            Some(28.0),
            "the last item starts out of full view"
        );
        let before = Scroll::offset(h.window(), list).y;
        h.key(Shortcut::new(ShortcutMods::ALT, Key::ArrowDown));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(label(&shell), "App & windows");
        assert!(
            Scroll::offset(h.window(), list).y > before,
            "the list scrolled"
        );
        assert_eq!(shown(&mut h), Some(28.0), "the whole item shows");
    }
}
