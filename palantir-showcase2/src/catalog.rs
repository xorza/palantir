//! The one table from a page to its content, and the search over it.

use palantir::{Key, Shortcut, ShortcutMods};

use crate::demos::arrange::sizing::SizingDemo;
use crate::demos::paint::shadows::Shadows;
use crate::entry::{Entry, Flow, Gesture, PageKind, source};
use crate::page::Page;
use crate::pages;
use crate::stage::Demo;

/// `page`'s content.
pub(crate) const fn entry(page: Page) -> &'static Entry {
    match page {
        Page::Sizing => SizingDemo::ENTRY,
        Page::Shadows => Shadows::ENTRY,
        Page::Controls => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Controls",
                    blurb: "Form controls wired together, button themes, and disclosure sections.",
                    gestures: &[
                        Gesture::Act("click"),
                        Gesture::Act("drag"),
                        Gesture::Chord(Shortcut::key(Key::Char(' '))),
                        Gesture::Act("←→"),
                    ],
                    source: source!("src/pages/controls.rs"),
                    show: |ui, app, k| pages::controls::build(ui, k, &app.appearance),
                }
            }
        }
        Page::Colors => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Colors",
                    blurb: "The color picker, its parts on their own, and the chip that opens it.",
                    gestures: &[
                        Gesture::Act("drag"),
                        Gesture::Chord(Shortcut::key(Key::Escape)),
                    ],
                    source: source!("src/pages/colors.rs"),
                    show: |ui, app, k| pages::colors::build(ui, k, &mut app.appearance),
                }
            }
        }
        Page::Tabs => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Tabs",
                    blurb: "A page view bound to an index, the chip strip on its own, and overflow.",
                    gestures: &[
                        Gesture::Act("←→"),
                        Gesture::Chord(Shortcut::key(Key::Home)),
                        Gesture::Chord(Shortcut::key(Key::End)),
                        Gesture::Chord(Shortcut::new(ShortcutMods::CTRL, Key::Tab)),
                        Gesture::Wheel(ShortcutMods::NONE),
                    ],
                    source: source!("src/pages/tabs.rs"),
                    show: |ui, _, k| pages::tabs::build(ui, k),
                }
            }
        }
        Page::Dock => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Fill),
                    label: "Dock",
                    blurb: "Tabbed panes that split, join and resize by drag.",
                    gestures: &[
                        Gesture::Act("drag chip"),
                        Gesture::Act("drag divider"),
                        Gesture::Act("right-click"),
                    ],
                    source: source!("src/pages/dock.rs"),
                    show: |ui, _, k| pages::dock::build(ui, k),
                }
            }
        }
        Page::CustomWidget => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Custom widget",
                    blurb: "A widget written against the public authoring API and nothing else.",
                    gestures: &[
                        Gesture::Act("click"),
                        Gesture::Chord(Shortcut::key(Key::Tab)),
                        Gesture::Act("↑↓"),
                    ],
                    source: source!("src/pages/custom_widget.rs"),
                    show: |ui, _, k| pages::custom_widget::build(ui, k),
                }
            }
        }
        Page::Overlays => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Overlays",
                    blurb: "Popups, anchors, a modal, tooltips, context menus and a menu bar, above the main tree.",
                    gestures: &[
                        Gesture::Act("click"),
                        Gesture::Act("hover"),
                        Gesture::Act("right-click"),
                        Gesture::Chord(Shortcut::key(Key::Escape)),
                    ],
                    source: source!("src/pages/overlays.rs"),
                    show: |ui, app, k| pages::overlays::build(ui, k, &app.appearance),
                }
            }
        }
        Page::TextInput => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Text input",
                    blurb: "Single- and multi-line editors, the edges they report, and IME composition.",
                    gestures: &[
                        Gesture::Act("type"),
                        Gesture::Chord(Shortcut::key(Key::Enter)),
                        Gesture::Chord(Shortcut::key(Key::Escape)),
                        Gesture::Act("Shift+arrows"),
                        Gesture::Act("IME"),
                    ],
                    source: source!("src/pages/text_input.rs"),
                    show: |ui, _, k| pages::text_input::build(ui, k),
                }
            }
        }
        Page::FocusRing => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Focus & keyboard",
                    blurb: "Tab traversal, the focus ring, arrow groups, and focus that stays inside an overlay.",
                    gestures: &[
                        Gesture::Chord(Shortcut::key(Key::Tab)),
                        Gesture::Chord(Shortcut::new(ShortcutMods::SHIFT, Key::Tab)),
                        Gesture::Act("←→↑↓"),
                        Gesture::Chord(Shortcut::key(Key::Enter)),
                        Gesture::Chord(Shortcut::key(Key::Char(' '))),
                        Gesture::Chord(Shortcut::key(Key::Escape)),
                    ],
                    source: source!("src/pages/focus.rs"),
                    show: |ui, app, k| pages::focus::build(ui, k, &mut app.appearance),
                }
            }
        }
        Page::Containers => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Containers",
                    blurb: "Stacks, wrapping flow, and grid tracks.",
                    gestures: &[Gesture::Act("drag"), Gesture::Act("resize window")],
                    source: source!("src/pages/containers.rs"),
                    show: |ui, _, k| pages::containers::build(ui, k),
                }
            }
        }
        Page::Text => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Text",
                    blurb: "Wrapping, and text inside Hug and Fill layouts.",
                    gestures: &[Gesture::Act("drag")],
                    source: source!("src/pages/text.rs"),
                    show: |ui, _, k| pages::text::build(ui, k),
                }
            }
        }
        Page::Clip => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Clip & transform",
                    blurb: "Clip modes against an overflowing child, and transforms on whole subtrees.",
                    gestures: &[],
                    source: source!("src/pages/clip.rs"),
                    show: |ui, _, k| pages::clip::build(ui, k),
                }
            }
        }
        Page::Scroll => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Fill),
                    label: "Scroll & zoom",
                    blurb: "Scroll viewports on three axes in resizable splitter panes; the two-axis one zooms \
                about the pointer.",
                    gestures: &[
                        Gesture::Wheel(ShortcutMods::NONE),
                        Gesture::Wheel(ShortcutMods::CTRL),
                        Gesture::Act("pinch"),
                        Gesture::Act("drag bar"),
                        Gesture::Act("double-click bar"),
                    ],
                    source: source!("src/pages/scroll.rs"),
                    show: |ui, _, k| pages::scroll::build(ui, k),
                }
            }
        }
        Page::Shapes => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Shapes",
                    blurb: "SDF triangles and raw meshes.",
                    gestures: &[],
                    source: source!("src/pages/shapes.rs"),
                    show: |ui, _, k| pages::shapes::build(ui, k),
                }
            }
        }
        Page::Strokes => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Strokes",
                    blurb: "Lines, polylines, béziers and arcs: widths, joins, caps and color.",
                    gestures: &[],
                    source: source!("src/pages/strokes.rs"),
                    show: |ui, _, k| pages::strokes::build(ui, k),
                }
            }
        }
        Page::Gradients => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Gradients",
                    blurb: "Linear, radial and conic brushes, spread modes and interpolation spaces.",
                    gestures: &[],
                    source: source!("src/pages/gradients.rs"),
                    show: |ui, _, k| pages::gradients::build(ui, k),
                }
            }
        }
        Page::Materials => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Materials",
                    blurb: "Materials: blur, frosted glass and glass, palantir's stock backdrop effects, on shapes and chrome.",
                    gestures: &[],
                    source: source!("src/pages/materials.rs"),
                    show: |ui, _, k| pages::materials::build(ui, k),
                }
            }
        }
        Page::Effects => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Effects",
                    blurb: "App-written WGSL effects: a background, press ripples, a ring and water.",
                    gestures: &[],
                    source: source!("src/pages/effects/mod.rs"),
                    show: |ui, _, k| pages::effects::build(ui, k),
                }
            }
        }
        Page::Icons => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Icons",
                    blurb: "SVG icons rasterized at the exact physical size they land on.",
                    gestures: &[
                        Gesture::Chord(Shortcut::ctrl('+')),
                        Gesture::Chord(Shortcut::ctrl('-')),
                    ],
                    source: source!("src/pages/icons.rs"),
                    show: |ui, _, k| pages::icons::build(ui, k),
                }
            }
        }
        Page::Images => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Images",
                    blurb: "Fit modes, tint, tiling, and sampling under magnification and minification.",
                    gestures: &[],
                    source: source!("src/pages/images.rs"),
                    show: |ui, _, k| pages::images::build(ui, k),
                }
            }
        }
        Page::Motion => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "Motion",
                    blurb: "Easing curves, and drag handling with no tracking code.",
                    gestures: &[Gesture::Act("click"), Gesture::Act("drag")],
                    source: source!("src/pages/motion.rs"),
                    show: |ui, _, k| pages::motion::build(ui, k),
                }
            }
        }
        Page::GpuView => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Fill),
                    label: "GPU view",
                    blurb: "Raw wgpu inside a widget, composited as an ordinary image.",
                    gestures: &[Gesture::Act("drag")],
                    source: source!("src/pages/gpu_view.rs"),
                    show: |ui, _, k| pages::gpu_view::build(ui, k),
                }
            }
        }
        Page::Windows => {
            const {
                &Entry {
                    kind: PageKind::Old(Flow::Scroll),
                    label: "App & windows",
                    blurb: "App state passed through the record closure, a second OS window that shares it, \
                and a window close the app can veto.",
                    gestures: &[
                        Gesture::Chord(Shortcut::key(Key::F8)),
                        Gesture::Act("close window"),
                    ],
                    source: source!("src/pages/windows.rs"),
                    show: |ui, app, k| pages::windows::build(ui, k, app),
                }
            }
        }
    }
}

/// The page labelled `label`, ignoring ASCII case.
pub(crate) fn find(label: &str) -> Option<Page> {
    Page::ALL
        .into_iter()
        .find(|&page| entry(page).label.eq_ignore_ascii_case(label))
}

/// The pages `query` finds, in the rail's order: by label, blurb or the APIs a feature shows,
/// ignoring ASCII case; an empty query finds every page.
pub(crate) fn matching(query: &str) -> impl DoubleEndedIterator<Item = Page> {
    Page::ALL.into_iter().filter(move |&page| {
        let Entry {
            kind, label, blurb, ..
        } = entry(page);
        let apis = match kind {
            PageKind::Feature(feature) => feature.apis,
            PageKind::Old(_) => &[],
        };
        [label, blurb]
            .into_iter()
            .chain(apis)
            .any(|text| contains_ignoring_case(text, query))
    })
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

#[cfg(test)]
mod tests {
    use crate::catalog;
    use crate::demos::arrange::sizing::SizingDemo;
    use crate::demos::paint::shadows::Shadows;
    use crate::entry::{Group, PageKind};
    use crate::page::Page;
    use crate::stage::test_internals::DemoCheck;

    /// A query finds a page by its label, its blurb or an API it shows, ASCII case ignored: "MESH"
    /// Shapes by "meshes", "béz" Strokes' "béziers", "kind::ins" Shadows; the empty query finds
    /// all.
    #[test]
    fn a_query_finds_pages_by_label_blurb_or_api() {
        let found = |query: &str| -> Vec<Page> { catalog::matching(query).collect() };
        assert_eq!(found(""), Page::ALL);
        assert_eq!(found("MESH"), [Page::Shapes]);
        assert_eq!(found("grad"), [Page::Gradients]);
        assert_eq!(found("kind::ins"), [Page::Shadows]);
        assert_eq!(found("béz"), [Page::Strokes]);
        assert_eq!(found("BÉZ"), [], "only ASCII letters fold");
        assert_eq!(found("no such page"), []);
    }

    /// Each page answers to its own label in any case, so no two share one, and to nothing else.
    #[test]
    fn a_label_finds_its_page() {
        for page in Page::ALL {
            let label = catalog::entry(page).label;
            assert_eq!(catalog::find(label), Some(page));
            assert_eq!(catalog::find(&label.to_uppercase()), Some(page));
        }
        assert_eq!(catalog::find("nowhere"), None);
    }

    /// The pages of one kind and group are adjacent, as the rail lists each group once.
    #[test]
    fn a_group_s_pages_are_adjacent() {
        let mut groups: Vec<Option<Group>> = Page::ALL
            .into_iter()
            .map(|page| match catalog::entry(page).kind {
                PageKind::Feature(feature) => Some(feature.group),
                PageKind::Old(_) => None,
            })
            .collect();
        groups.dedup();
        assert_eq!(groups, [Some(Group::Arrange), Some(Group::Paint), None]);
    }

    /// Each feature's code cuts and names every knob it draws in every preset, and uses each API it
    /// lists.
    #[test]
    fn each_feature_s_code_shows_its_knobs_and_apis() {
        let checks = [DemoCheck::of::<SizingDemo>(), DemoCheck::of::<Shadows>()];
        let mut checks = checks.into_iter();
        for page in Page::ALL {
            let entry = catalog::entry(page);
            if !matches!(entry.kind, PageKind::Feature(_)) {
                continue;
            }
            let check = checks.next().expect("a check for each feature, in order");
            assert_eq!(check.entry.label, entry.label);
            (check.check)(page);
        }
        assert_eq!(checks.count(), 0);
    }
}
