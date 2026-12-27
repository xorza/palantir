//! Scroll and zoom: Messier's 110 objects, as a map, a list or a strip.

use crate::action::Ui;
use palantir::glam::Vec2;
use palantir::{
    BarMode, Button, Configure, Panel, Scroll, ShortcutMods, SizeSpec, Sizing, Spacing, Text,
    VAlign, WidgetId, ZoomFactor, fmt,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
use crate::stage::{self, Demo, Preset};

const OBJECTS: i32 = 110;
/// The map's objects in one row.
const COLS: i32 = 11;
/// One press of a zoom button.
const ZOOM_STEP: f32 = 1.25;

#[derive(Clone, Copy, Debug, PartialEq)]
enum View {
    Map,
    List,
    Strip,
}
const VIEWS: [Choice<View>; 3] = [
    choice!("Map", View::Map),
    choice!("List", View::List),
    choice!("Strip", View::Strip),
];
const BARS: [Choice<BarMode>; 3] = [
    choice!("Reserved", BarMode::Reserved),
    choice!("Overlay", BarMode::Overlay),
    choice!("Hidden", BarMode::Hidden),
];

#[derive(Debug)]
pub(crate) struct ScrollDemo {
    view: View,
    bars: BarMode,
    margin: f32,
    object: i32,
    /// The object clicked last.
    picked: Option<i32>,
}

impl Default for ScrollDemo {
    fn default() -> Self {
        Self {
            view: View::Map,
            bars: BarMode::Reserved,
            margin: 0.0,
            object: 57,
            picked: None,
        }
    }
}

impl Demo for ScrollDemo {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Arrange,
            seen_in: &[Page::Develop, Page::Patchbay],
            apis: &[
                api!(Scroll::vertical),
                api!(Scroll::horizontal),
                api!(Scroll::both),
                api!(Scroll::zoomable),
                api!(Scroll::zoom_by),
                api!(Scroll::reveal),
                api!(Scroll::bar_mode),
                api!(Scroll::content_margin as fn(Scroll<'static>, Spacing) -> Scroll<'static>),
                api!(Scroll::set_offset),
            ],
        }),
        label: "Scroll & zoom",
        blurb: "One axis or both, zoomed about the pointer; a click lands on what it shows at any zoom.",
        gestures: &[
            Gesture::Wheel(ShortcutMods::NONE),
            Gesture::Wheel(ShortcutMods::CTRL),
            Gesture::Act("pinch"),
        ],
        source: source!("src/demos/arrange/scroll.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Map",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "List",
            set: |d| {
                *d = Self {
                    view: View::List,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Strip",
            set: |d| {
                *d = Self {
                    view: View::Strip,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Bars over the content",
            set: |d| {
                *d = Self {
                    view: View::List,
                    bars: BarMode::Overlay,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Room past the edges",
            set: |d| {
                *d = Self {
                    margin: 120.0,
                    bars: BarMode::Hidden,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        inspector.choice("view", &mut self.view, &VIEWS);
        inspector.choice("bars", &mut self.bars, &BARS);
        let margin = Number {
            range: 0.0..=240.0,
            step: 8.0,
            unit: " px",
        };
        inspector.number("margin", &mut self.margin, margin);
        inspector.group("Reveal");
        inspector.count("object", &mut self.object, 1..=OBJECTS);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        let mut scroll = match self.view {
            View::Map => Scroll::both().zoomable(),
            View::List => Scroll::vertical(),
            View::Strip => Scroll::horizontal(),
        };
        scroll = scroll
            .id(scroll_id())
            .bar_mode(self.bars)
            .content_margin(self.margin);
        Panel::vstack().size(SizeSpec::FILL).show(ui, |ui| {
            // Before the scroll, so a press moves it in the frame it lands.
            match toolbar(ui, k, self.view, self.picked) {
                Some(Action::Reveal) => scroll = scroll.reveal(object_id(self.object)),
                Some(Action::Zoom(factor)) => scroll = scroll.zoom_by(factor),
                Some(Action::Reset) => {
                    Scroll::set_zoom(ui, scroll_id(), 1.0);
                    Scroll::set_offset(ui, scroll_id(), Vec2::ZERO);
                }
                None => {}
            }
            scroll.size(SizeSpec::FILL).show(ui, |ui| {
                if let Some(object) = objects(ui, self.view, self.picked) {
                    self.picked = Some(object);
                }
            });
        });
    }
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Reveal,
    Zoom(ZoomFactor),
    Reset,
}

fn toolbar(ui: &mut Ui, k: Kit, view: View, picked: Option<i32>) -> Option<Action> {
    let zooms = view == View::Map;
    let mut action = None;
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .padding(M.space.md)
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let zoom = |factor| Action::Zoom(ZoomFactor::new(factor).expect("over zero"));
            for (label, disabled, pressed) in [
                ("Reveal", false, Action::Reveal),
                ("−", !zooms, zoom(1.0 / ZOOM_STEP)),
                ("+", !zooms, zoom(ZOOM_STEP)),
                ("Reset", false, Action::Reset),
            ] {
                let button = Button::new().id_salt(label).label(label).disabled(disabled);
                if button.show(ui).clicked() {
                    action = Some(pressed);
                }
            }
            let at = Scroll::offset(ui, scroll_id());
            let scale = Scroll::zoom(ui, scroll_id());
            let place = match picked {
                Some(object) => fmt!(ui, "{:.0}, {:.0}  {scale:.2}×  M{object}", at.x, at.y),
                None => fmt!(ui, "{:.0}, {:.0}  {scale:.2}×", at.x, at.y),
            };
            Text::new(place).style(&k.t.mono(k.t.ink_dim)).show(ui);
        });
    action
}

/// Every object, and the one clicked in this frame.
fn objects(ui: &mut Ui, view: View, picked: Option<i32>) -> Option<i32> {
    let (panel, size) = match view {
        View::Map => (
            Panel::wrap_hstack().size((Sizing::fixed(MAP_W), Sizing::HUG)),
            (Sizing::fixed(OBJECT_W), Sizing::fixed(48.0)),
        ),
        View::List => (
            Panel::vstack().size(SizeSpec::FILL_W),
            (Sizing::FILL, Sizing::fixed(32.0)),
        ),
        View::Strip => (
            Panel::hstack().size(SizeSpec::FILL_H),
            (Sizing::fixed(OBJECT_W), Sizing::FILL),
        ),
    };
    let mut clicked = None;
    panel
        .padding(M.space.md)
        .gap(GAP)
        .line_gap(GAP)
        .show(ui, |ui| {
            for object in 1..=OBJECTS {
                let label = fmt!(ui, "M{object}");
                let button = Button::new()
                    .id(object_id(object))
                    .label(label)
                    .size(size)
                    .selected(picked == Some(object))
                    .show(ui);
                if button.clicked() {
                    clicked = Some(object);
                }
            }
        });
    clicked
}

const OBJECT_W: f32 = 72.0;
const GAP: f32 = 4.0;
#[expect(clippy::cast_precision_loss, reason = "eleven")]
const MAP_W: f32 = COLS as f32 * (OBJECT_W + GAP) - GAP + 2.0 * M.space.md;

fn scroll_id() -> WidgetId {
    WidgetId::from_hash("showcase::scroll::view")
}

fn object_id(object: i32) -> WidgetId {
    scroll_id().with(object)
}

#[cfg(test)]
mod tests {
    use palantir::glam::{UVec2, Vec2};
    use palantir::{Harness, Metrics, Scroll};

    use crate::action::Action;
    use crate::app_state::MAIN_WINDOW;
    use crate::demos::arrange::scroll::{ScrollDemo, object_id, scroll_id};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::{demo, set_preset};

    fn opened(preset: &str) -> (Harness<Action>, Shell) {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Scroll, h.assets());
        for _ in 0..2 {
            shell.frame(&mut h, |shell, ui| {
                set_preset::<ScrollDemo>(shell, preset);
                shell.show(MAIN_WINDOW, ui);
            });
        }
        (h, shell)
    }

    /// Reveal pans the list the least that shows object 57, the knob's start: its end, at
    /// 12 + 56 × (32 + 4) + 32 = 2060 px down the content, meets the view's bottom. Object 1, above
    /// the view after that, comes to the top, 12 px of padding from the content's.
    #[test]
    fn reveal_brings_the_object_into_view() {
        assert_eq!(Metrics::DEFAULT.space.md, 12.0);
        let (mut h, mut shell) = opened("List");
        let offset = |h: &Harness<Action>| Scroll::offset(h.ui(), scroll_id()).y;
        assert_eq!(offset(&h), 0.0);
        let view = h.ui().response_for(scroll_id()).layout_rect.unwrap().size.h;
        h.click("Reveal");
        h.frame_app(&mut shell);
        assert_eq!(offset(&h), 2060.0 - view);
        demo::<ScrollDemo, _>(&mut shell, |scroll| scroll.object = 1);
        h.click("Reveal");
        h.frame_app(&mut shell);
        assert_eq!(offset(&h), 12.0);
    }

    /// A press of the zoom's button scales the map by its step, and a click then picks the object
    /// shown under it; Reset puts the map back.
    #[test]
    fn a_click_lands_through_the_zoom() {
        let (mut h, mut shell) = opened("Map");
        h.click("+");
        h.frame_app(&mut shell);
        assert_eq!(Scroll::zoom(h.ui(), scroll_id()), 1.25);
        h.frame_app(&mut shell);
        let shown = h.ui().response_for(object_id(2)).rect.unwrap();
        assert_eq!(shown.size.w, 72.0 * 1.25);
        h.click(shown.center());
        h.frame_app(&mut shell);
        let picked = demo::<ScrollDemo, _>(&mut shell, |scroll| scroll.picked);
        assert_eq!(picked, Some(2));
        h.click("Reset");
        h.frame_app(&mut shell);
        assert_eq!(Scroll::zoom(h.ui(), scroll_id()), 1.0);
        assert_eq!(Scroll::offset(h.ui(), scroll_id()), Vec2::ZERO);
    }
}
