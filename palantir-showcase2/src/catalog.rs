//! The table of the tour's pages, and the search over it.

use palantir::{Configure, Panel, SizeSpec, Text, TextWrap, Ui, VAlign, WidgetId};

use crate::app_state::AppState;
use crate::look::kit::Kit;
use crate::look::tokens::{M, MEASURE, Tokens};
use crate::pages;
use crate::scaffold::chip::Chip;

/// A navigation rail heading; pages of one group are adjacent in [`PAGES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Widgets,
    Input,
    Layout,
    Paint,
    Runtime,
}

impl Group {
    pub(crate) const fn heading(self) -> &'static str {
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
pub(crate) enum Flow {
    /// Wrapped in a vertical `Scroll`, so it may exceed the window. The default.
    Scroll,
    /// Handed the card's leftover height, for pages whose demo is a viewport.
    Fill,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Page {
    pub(crate) group: Group,
    pub(crate) label: &'static str,
    pub(crate) blurb: &'static str,
    /// Keys and gestures the page answers to, shown as keycaps.
    pub(crate) keys: &'static [&'static str],
    pub(crate) flow: Flow,
    /// The page's file, from the repository's root.
    pub(crate) source: &'static str,
    /// Every page takes the app state; pages that ignore it take `_`.
    pub(crate) build: fn(&mut Ui, &mut AppState, Kit),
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
    pub(crate) fn header(&self, ui: &mut Ui, t: Tokens) {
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
        concat!("palantir-showcase2/src/pages/", stringify!($module), ".rs")
    }};
    (mod $module:ident) => {{
        let _ = pages::$module::build;
        concat!(
            "palantir-showcase2/src/pages/",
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
        build: |ui, app, k| pages::controls::build(ui, k, &app.appearance),
    },
    Page {
        group: Group::Widgets,
        label: "Colors",
        blurb: "The color picker, its parts on their own, and the chip that opens it.",
        keys: &["drag", "Esc"],
        flow: Flow::Scroll,
        source: source!(colors),
        build: |ui, app, k| pages::colors::build(ui, k, &mut app.appearance),
    },
    Page {
        group: Group::Widgets,
        label: "Tabs",
        blurb: "A page view bound to an index, the chip strip on its own, and overflow.",
        keys: &["←→", "Home", "End", "Ctrl+Tab", "wheel"],
        flow: Flow::Scroll,
        source: source!(tabs),
        build: |ui, _, k| pages::tabs::build(ui, k),
    },
    Page {
        group: Group::Widgets,
        label: "Dock",
        blurb: "Tabbed panes that split, join and resize by drag.",
        keys: &["drag chip", "drag divider", "right-click"],
        flow: Flow::Fill,
        source: source!(dock),
        build: |ui, _, k| pages::dock::build(ui, k),
    },
    Page {
        group: Group::Widgets,
        label: "Custom widget",
        blurb: "A widget written against the public authoring API and nothing else.",
        keys: &["click", "Tab", "↑↓"],
        flow: Flow::Scroll,
        source: source!(custom_widget),
        build: |ui, _, k| pages::custom_widget::build(ui, k),
    },
    Page {
        group: Group::Widgets,
        label: "Overlays",
        blurb: "Popups, anchors, a modal, tooltips, context menus and a menu bar, above the main tree.",
        keys: &["click", "hover", "right-click", "Esc"],
        flow: Flow::Scroll,
        source: source!(overlays),
        build: |ui, app, k| pages::overlays::build(ui, k, &mut app.appearance),
    },
    Page {
        group: Group::Input,
        label: "Text input",
        blurb: "Single- and multi-line editors, the edges they report, and IME composition.",
        keys: &["type", "Enter", "Esc", "Shift+arrows", "IME"],
        flow: Flow::Scroll,
        source: source!(text_input),
        build: |ui, _, k| pages::text_input::build(ui, k),
    },
    Page {
        group: Group::Input,
        label: "Focus & keyboard",
        blurb: "Tab traversal, the focus ring, arrow groups, and focus that stays inside an overlay.",
        keys: &["Tab", "Shift+Tab", "←→↑↓", "Enter", "Space", "Esc"],
        flow: Flow::Scroll,
        source: source!(focus),
        build: |ui, app, k| pages::focus::build(ui, k, &mut app.appearance),
    },
    Page {
        group: Group::Layout,
        label: "Sizing & spacing",
        blurb: "Sizing, justification, alignment, padding, margin, gap and visibility.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(sizing),
        build: |ui, _, k| pages::sizing::build(ui, k),
    },
    Page {
        group: Group::Layout,
        label: "Containers",
        blurb: "Stacks, wrapping flow, and grid tracks.",
        keys: &["drag", "resize window"],
        flow: Flow::Scroll,
        source: source!(containers),
        build: |ui, _, k| pages::containers::build(ui, k),
    },
    Page {
        group: Group::Layout,
        label: "Text",
        blurb: "Wrapping, and text inside Hug and Fill layouts.",
        keys: &["drag"],
        flow: Flow::Scroll,
        source: source!(text),
        build: |ui, _, k| pages::text::build(ui, k),
    },
    Page {
        group: Group::Layout,
        label: "Clip & transform",
        blurb: "Clip modes against an overflowing child, and transforms on whole subtrees.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(clip),
        build: |ui, _, k| pages::clip::build(ui, k),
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
        build: |ui, _, k| pages::scroll::build(ui, k),
    },
    Page {
        group: Group::Paint,
        label: "Shapes",
        blurb: "SDF triangles and raw meshes.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(shapes),
        build: |ui, _, k| pages::shapes::build(ui, k),
    },
    Page {
        group: Group::Paint,
        label: "Strokes",
        blurb: "Lines, polylines, béziers and arcs: widths, joins, caps and color.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(strokes),
        build: |ui, _, k| pages::strokes::build(ui, k),
    },
    Page {
        group: Group::Paint,
        label: "Gradients",
        blurb: "Linear, radial and conic brushes, spread modes and interpolation spaces.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(gradients),
        build: |ui, _, k| pages::gradients::build(ui, k),
    },
    Page {
        group: Group::Paint,
        label: "Shadows",
        blurb: "Drop and inset shadows, as shapes and as widget chrome.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(shadows),
        build: |ui, _, k| pages::shadows::build(ui, k),
    },
    Page {
        group: Group::Paint,
        label: "Materials",
        blurb: "Materials: blur, frosted glass and glass, palantir's stock backdrop effects, on shapes and chrome.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(materials),
        build: |ui, _, k| pages::materials::build(ui, k),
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
        build: |ui, _, k| pages::icons::build(ui, k),
    },
    Page {
        group: Group::Paint,
        label: "Images",
        blurb: "Fit modes, tint, tiling, and sampling under magnification and minification.",
        keys: &[],
        flow: Flow::Scroll,
        source: source!(images),
        build: |ui, _, k| pages::images::build(ui, k),
    },
    Page {
        group: Group::Runtime,
        label: "Motion",
        blurb: "Easing curves, and drag handling with no tracking code.",
        keys: &["click", "drag"],
        flow: Flow::Scroll,
        source: source!(motion),
        build: |ui, _, k| pages::motion::build(ui, k),
    },
    Page {
        group: Group::Runtime,
        label: "GPU view",
        blurb: "Raw wgpu inside a widget, composited as an ordinary image.",
        keys: &["drag"],
        flow: Flow::Fill,
        source: source!(gpu_view),
        build: |ui, _, k| pages::gpu_view::build(ui, k),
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::catalog::PAGES;

    /// Every page's source is a file of the repository, so the header names no file that is gone.
    #[test]
    fn the_sources_name_real_files() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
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
}
