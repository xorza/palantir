//! Scroll and zoom: Messier's 110 objects, as a map, a list or a strip.

use palantir::glam::Vec2;
use palantir::{
    BarMode, Button, Configure, Panel, Scroll, ShortcutMods, SizeSpec, Sizing, Spacing, Text,
    UiCommands, VAlign, WidgetId, ZoomConfig, ZoomFactor, fmt,
};

use crate::action::Ui;
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::change;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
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
                api!(Scroll::zoom_config),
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
        prepare: stage::prepare::<Self>,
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

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(view), &VIEWS);
        inspector.choice(field!(bars), &BARS);
        let margin = Number {
            range: 0.0..=240.0,
            step: 8.0,
            unit: " px",
        };
        inspector.number(field!(margin), margin);
        inspector.group("Reveal");
        inspector.count(field!(object), 1..=OBJECTS);
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let scroll = match self.view {
            View::Map => Scroll::both().zoom_config(ZoomConfig::default()),
            View::List => Scroll::vertical(),
            View::Strip => Scroll::horizontal(),
        };
        Panel::vstack().size(SizeSpec::FILL).show(ui, |ui| {
            let reveal = object_id(self.object);
            toolbar(ui, k, self.view, self.picked, reveal);
            scroll
                .id(scroll_id())
                .bar_mode(self.bars)
                .content_margin(self.margin)
                .size(SizeSpec::FILL)
                .show(ui, |ui| objects(ui, self.view, self.picked));
        });
    }
}

fn toolbar(ui: &mut Ui, k: Kit, view: View, picked: Option<i32>, reveal: WidgetId) {
    type Ask = fn(&mut UiCommands, WidgetId);
    let zooms = view == View::Map;
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .padding(M.space.md)
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let asks: [(&str, bool, Ask); 4] = [
                ("Reveal", true, |commands, reveal| {
                    Scroll::reveal(commands, scroll_id(), reveal);
                }),
                ("−", zooms, |commands, _| zoom(commands, 1.0 / ZOOM_STEP)),
                ("+", zooms, |commands, _| zoom(commands, ZOOM_STEP)),
                ("Reset", true, |commands, _| {
                    Scroll::set_zoom(commands, scroll_id(), 1.0);
                    Scroll::set_offset(commands, scroll_id(), Vec2::ZERO);
                }),
            ];
            for (label, enabled, ask) in asks {
                Button::new()
                    .id_salt(label)
                    .label(label)
                    .disabled(!enabled)
                    .show(ui)
                    .on_click(ui, move |_| {
                        stage::ask(move |_, commands| ask(commands, reveal))
                    });
            }
            let at = Scroll::offset(ui, scroll_id());
            let scale = Scroll::zoom(ui, scroll_id());
            let place = match picked {
                Some(object) => fmt!(ui, "{:.0}, {:.0}  {scale:.2}×  M{object}", at.x, at.y),
                None => fmt!(ui, "{:.0}, {:.0}  {scale:.2}×", at.x, at.y),
            };
            Text::new(place).style(&k.t.mono(k.t.ink_dim)).show(ui);
        });
}

fn zoom(commands: &mut UiCommands, factor: f32) {
    let factor = ZoomFactor::new(factor).expect("over zero");
    Scroll::zoom_by(commands, scroll_id(), factor);
}

fn objects(ui: &mut Ui, view: View, picked: Option<i32>) {
    let buttons = |ui: &mut Ui, size: (Sizing, Sizing)| {
        for object in 1..=OBJECTS {
            let label = fmt!(ui, "M{object}");
            Button::new()
                .id(object_id(object))
                .label(label)
                .size(size)
                .selected(picked == Some(object))
                .show(ui)
                .on_click(ui, move |_| {
                    change(move |demo: &mut ScrollDemo| demo.picked = Some(object))
                });
        }
    };
    match view {
        View::Map => {
            let map = Panel::wrap_hstack().gap(GAP).line_gap(GAP);
            let size = (Sizing::fixed(OBJECT_W), Sizing::fixed(48.0));
            map.size((MAP_W, Sizing::HUG))
                .padding(M.space.md)
                .show(ui, |ui| buttons(ui, size));
        }
        View::List => {
            let list = Panel::vstack().gap(GAP).size(SizeSpec::FILL_W);
            let size = (Sizing::FILL, Sizing::fixed(32.0));
            list.padding(M.space.md).show(ui, |ui| buttons(ui, size));
        }
        View::Strip => {
            let strip = Panel::hstack().gap(GAP).size(SizeSpec::FILL_H);
            let size = (Sizing::fixed(OBJECT_W), Sizing::FILL);
            strip.padding(M.space.md).show(ui, |ui| buttons(ui, size));
        }
    }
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
            set_preset::<ScrollDemo>(&mut shell, preset);
            h.frame_app(&mut shell);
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
        let offset = |h: &Harness<Action>| Scroll::offset(h.window(), scroll_id()).y;
        assert_eq!(offset(&h), 0.0);
        let view = h
            .shown()
            .response_for(scroll_id())
            .layout_rect
            .unwrap()
            .size
            .h;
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
        assert_eq!(Scroll::zoom(h.window(), scroll_id()), 1.25);
        h.frame_app(&mut shell);
        let shown = h.shown().response_for(object_id(2)).rect.unwrap();
        assert_eq!(shown.size.w, 72.0 * 1.25);
        h.click(shown.center());
        h.frame_app(&mut shell);
        let picked = demo::<ScrollDemo, _>(&mut shell, |scroll| scroll.picked);
        assert_eq!(picked, Some(2));
        h.click("Reset");
        h.frame_app(&mut shell);
        assert_eq!(Scroll::zoom(h.window(), scroll_id()), 1.0);
        assert_eq!(Scroll::offset(h.window(), scroll_id()), Vec2::ZERO);
    }
}
