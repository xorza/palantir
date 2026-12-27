//! Develop: a raw picture and the panes that develop it, each setting shown in the frame it moves.

use palantir::widget::Recorder;
mod curve;
mod print;
mod recipe;
mod scene;
mod tone_view;

use std::ops::RangeInclusive;

use crate::action::{Action, Ui};
use palantir::glam::Vec2;
use palantir::{
    Align, BarMode, Button, ColorButton, ColorPicker, Configure, DockDrop, DockOperation,
    DockState, DockTabs, DockView, ImageFilter, ImageHandle, ImagePaint, InternedStr, Panel, Rect,
    RgbaF32, Scroll, Shape, ShortcutMods, Size, SizeSpec, Sizing, Slider, SplitHalf, SplitSide,
    SplitSize, TabbedView, Text, VAlign, WidgetId, ZoomConfig, fmt,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Gesture, PageKind, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::samples::develop::curve::Curve;
use crate::samples::develop::print::Print;
use crate::samples::develop::recipe::{Channel, Recipe};
use crate::samples::develop::tone_view::ToneView;
use crate::samples::part::Part;

pub(crate) const ENTRY: &Entry = &Entry {
    kind: PageKind::Sample,
    label: "Develop",
    blurb: "A raw picture and the panes that develop it: move a slider, bend the curve, zoom in.",
    gestures: &[
        Gesture::Act("drag"),
        Gesture::Wheel(ShortcutMods::NONE),
        Gesture::Wheel(ShortcutMods::CTRL),
    ],
    source: source!("src/samples/develop/mod.rs"),
    show,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Pane {
    Picture,
    Tones,
    Adjust,
    Looks,
    Curve,
}

impl Pane {
    const fn label(self) -> &'static str {
        match self {
            Self::Picture => "Picture",
            Self::Tones => "Tones",
            Self::Adjust => "Adjust",
            Self::Looks => "Looks",
            Self::Curve => "Curve",
        }
    }
}

#[derive(Debug)]
struct Develop {
    dock: DockState<Pane>,
    /// What this frame's gestures asked of the panes, a buffer kept from frame to frame.
    operations: Vec<DockOperation<Pane>>,
    recipe: Recipe,
    /// Made as the page first opens.
    print: Option<Print>,
    /// The channel whose curve shows.
    channel: usize,
    tones: ToneView,
    /// The zoom that fits the picture to its pane, while the picture follows it.
    fitted: Option<f32>,
}

impl Default for Develop {
    fn default() -> Self {
        Self {
            dock: arranged(),
            operations: Vec::new(),
            recipe: Recipe::default(),
            print: None,
            channel: 0,
            tones: ToneView::default(),
            fitted: Some(1.0),
        }
    }
}

/// The picture beside a column of three panes: its tones, its settings, its curve.
fn arranged() -> DockState<Pane> {
    let mut dock = DockState::new(Pane::Picture);
    let column = SplitSize::Fixed {
        half: SplitHalf::Second,
        px: 300.0,
    };
    // Each stands beside the one before it.
    for (tab, beside, side, size) in [
        (Pane::Tones, Pane::Picture, SplitSide::Right, column),
        (
            Pane::Adjust,
            Pane::Tones,
            SplitSide::Bottom,
            SplitSize::Ratio(0.2),
        ),
        (
            Pane::Curve,
            Pane::Adjust,
            SplitSide::Bottom,
            SplitSize::Ratio(0.48),
        ),
    ] {
        dock.apply(DockOperation::OpenTab { tab });
        let group = dock.find_tab(beside).expect("opened before").group;
        let to = DockDrop::Split { group, side, size };
        dock.apply(DockOperation::MoveTab { tab, to });
    }
    let adjust = dock.find_tab(Pane::Adjust).expect("opened above");
    dock.apply(DockOperation::FocusGroup {
        group: adjust.group,
    });
    dock.apply(DockOperation::OpenTab { tab: Pane::Looks });
    dock.apply(DockOperation::ActivateTab { tab: Pane::Adjust });
    dock
}

fn dock_id() -> WidgetId {
    WidgetId::from_hash("showcase::develop::dock")
}

fn picture_id() -> WidgetId {
    WidgetId::from_hash("showcase::develop::picture")
}

fn before_id() -> WidgetId {
    WidgetId::from_hash("showcase::develop::before")
}

fn show(ui: &mut Ui, app: &mut AppState, k: Kit) {
    app.with_page::<Develop, _>(|app, state| {
        DockView::scan(ui, dock_id(), &state.dock, &mut state.operations);
        for operation in state.operations.drain(..) {
            state.dock.apply(operation);
        }
        state
            .tones
            .edit(ui, &mut state.recipe.curves[state.channel]);
        Part::of(Page::Dock, SizeSpec::FILL).show(ui, app, k, |ui, app| {
            let print = state
                .print
                .get_or_insert_with(|| Print::new(&mut app.assets, &state.recipe));
            let mut panes = Panes {
                k,
                app,
                recipe: &mut state.recipe,
                print,
                channel: &mut state.channel,
                tones: &mut state.tones,
                fitted: &mut state.fitted,
            };
            DockView::emitting(dock_id(), &state.dock, &mut state.operations)
                .min_pane(110.0)
                .show(ui, &mut panes);
        });
        for operation in state.operations.drain(..) {
            state.dock.apply(operation);
        }
    });
}

#[derive(Debug)]
struct Panes<'a> {
    k: Kit,
    app: &'a mut AppState,
    recipe: &'a mut Recipe,
    print: &'a mut Print,
    channel: &'a mut usize,
    tones: &'a mut ToneView,
    fitted: &'a mut Option<f32>,
}

impl DockTabs for Panes<'_> {
    type Tab = Pane;

    type Action = Action;

    fn label(&mut self, ui: &mut Recorder, tab: Pane) -> InternedStr {
        ui.intern(tab.label())
    }

    fn closable(&mut self, _tab: Pane) -> bool {
        false
    }

    fn body(&mut self, ui: &mut Ui, tab: Pane, _size: Option<Size>) {
        match tab {
            Pane::Picture => self.picture(ui),
            Pane::Tones => self.tones.histogram(ui, self.k, self.print.tones()),
            Pane::Adjust => settings(ui, |ui| self.adjust(ui)),
            Pane::Looks => settings(ui, |ui| self.looks(ui)),
            Pane::Curve => self.curve(ui),
        }
    }
}

impl Panes<'_> {
    fn picture(&mut self, ui: &mut Ui) {
        // Held, the button shows the picture as it was shot.
        let before = ui.response_for(before_id()).is_pressed();
        let as_shot = Recipe::default();
        let recipe = if before { &as_shot } else { &*self.recipe };
        let handle = self.print.by(&mut self.app.assets, recipe).clone();
        let k = self.k;
        Panel::vstack().size(SizeSpec::FILL).show(ui, |ui| {
            let viewport = ui.tracked_size(picture_id());
            Part::of(Page::Images, SizeSpec::FILL)
                .inside()
                .show(ui, self.app, k, |ui, _| {
                    zoomed(ui, viewport, self.fitted, handle);
                });
            Part::of(Page::Scroll, SizeSpec::FILL_W)
                .small()
                .show(ui, self.app, k, |ui, _| {
                    toolbar(ui, k, viewport, self.fitted);
                });
        });
    }

    fn adjust(&mut self, ui: &mut Ui) {
        let k = self.k;
        let recipe = &*self.recipe;
        setting(
            ui,
            k,
            "Exposure",
            recipe.exposure,
            |r| &mut r.exposure,
            STOPS,
        );
        setting(
            ui,
            k,
            "Contrast",
            recipe.contrast,
            |r| &mut r.contrast,
            EITHER_WAY,
        );
        setting(
            ui,
            k,
            "Highlights",
            recipe.highlights,
            |r| &mut r.highlights,
            EITHER_WAY,
        );
        setting(
            ui,
            k,
            "Shadows",
            recipe.shadows,
            |r| &mut r.shadows,
            EITHER_WAY,
        );
        setting(
            ui,
            k,
            "Warmth",
            recipe.warmth,
            |r| &mut r.warmth,
            EITHER_WAY,
        );
        setting(
            ui,
            k,
            "Saturation",
            recipe.saturation,
            |r| &mut r.saturation,
            0.0..=2.0,
        );
        let tint = recipe.tint;
        Part::of(Page::Color, SizeSpec::FILL_W).show(ui, self.app, k, |ui, _| {
            row(ui, k, "Tint", |ui| {
                ColorButton::new(ColorPicker::new(tint).alpha(true))
                    .show(ui)
                    .on_change(ui, |tint| {
                        Action::page(move |develop: &mut Develop| develop.recipe.tint = tint)
                    });
            });
        });
    }

    fn looks(&mut self, ui: &mut Ui) {
        Panel::wrap_hstack()
            .size(SizeSpec::FILL_W)
            .gap(M.space.sm)
            .line_gap(M.space.sm)
            .show(ui, |ui| {
                for look in &LOOKS {
                    let picked = *self.recipe == (look.recipe)();
                    let button = Button::new().label(look.name).selected(picked);
                    if button.show(ui).clicked() {
                        *self.recipe = (look.recipe)();
                    }
                }
            });
    }

    fn curve(&mut self, ui: &mut Ui) {
        let k = self.k;
        let curves = &self.recipe.curves;
        Part::of(Page::Tabs, SizeSpec::FILL)
            .inside()
            .show(ui, self.app, k, |ui, app| {
                TabbedView::labeled(self.channel, &Channel::ALL, |channel| channel.label())
                    .size(SizeSpec::FILL)
                    .show(ui, |ui, idx| {
                        Part::of(Page::Drag, SizeSpec::FILL).inside_foot().show(
                            ui,
                            app,
                            k,
                            |ui, _| {
                                self.tones.curve(ui, k, &curves[idx], Channel::ALL[idx]);
                            },
                        );
                    });
            });
    }
}

/// A pane of rows, which scrolls where it is too low for them.
fn settings(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Scroll::vertical()
        .id_salt("settings")
        .size(SizeSpec::FILL)
        .overlay_bars()
        .padding(M.space.lg)
        .gap(M.space.md)
        .show(ui, body);
}

const STOPS: RangeInclusive<f64> = -3.0..=3.0;
const EITHER_WAY: RangeInclusive<f64> = -1.0..=1.0;

/// A slider between its name and its value, both of one width in every row.
fn setting(
    ui: &mut Ui,
    k: Kit,
    label: &'static str,
    value: f32,
    slot: fn(&mut Recipe) -> &mut f32,
    range: RangeInclusive<f64>,
) {
    row(ui, k, label, |ui| {
        Slider::new(value, range)
            .step(0.01)
            .size(SizeSpec::FILL_W)
            .show(ui)
            .on_change(ui, move |value| {
                Action::page(move |develop: &mut Develop| *slot(&mut develop.recipe) = value)
            });
        // No sign on a zero that is one.
        let shown = if value.abs() < 0.005 { 0.0 } else { value };
        let shown = fmt!(ui, "{shown:.2}");
        Text::new(shown)
            .style(&k.t.mono(k.t.ink_dim))
            .size((Sizing::fixed(40.0), Sizing::HUG))
            .text_align(Align::RIGHT)
            .show(ui);
    });
}

fn row(ui: &mut Ui, k: Kit, label: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .id_salt(label)
        .size(SizeSpec::FILL_W)
        .gap(M.space.md)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new(label)
                .style(&k.t.dim())
                .size((Sizing::fixed(76.0), Sizing::HUG))
                .show(ui);
            body(ui);
        });
}

#[derive(Debug)]
struct Look {
    name: &'static str,
    recipe: fn() -> Recipe,
}

const LOOKS: [Look; 5] = [
    Look {
        name: "As shot",
        recipe: Recipe::default,
    },
    Look {
        name: "Ember",
        recipe: || Recipe {
            exposure: 0.35,
            warmth: 0.45,
            contrast: 0.35,
            saturation: 1.35,
            tint: RgbaF32::hexa(0x3a16_6060),
            ..Recipe::default()
        },
    },
    Look {
        name: "Blue hour",
        recipe: || Recipe {
            exposure: -0.4,
            warmth: -0.7,
            highlights: -0.4,
            shadows: 0.3,
            saturation: 0.85,
            ..Recipe::default()
        },
    },
    Look {
        name: "Faded",
        recipe: || Recipe {
            exposure: 0.5,
            contrast: -0.4,
            curves: faded(),
            saturation: 0.7,
            ..Recipe::default()
        },
    },
    Look {
        name: "Silver",
        recipe: || Recipe {
            contrast: 0.6,
            shadows: 0.4,
            saturation: 0.0,
            ..Recipe::default()
        },
    },
];

/// Blacks lifted and whites held back.
fn faded() -> [Curve; Channel::ALL.len()] {
    let mut curves = [Curve::default(); _];
    curves[0] = Curve::through(&[
        Vec2::new(0.0, 0.14),
        Vec2::new(0.5, 0.5),
        Vec2::new(1.0, 0.92),
    ]);
    curves
}

/// From a quarter of a texel's size to 16 px a texel.
const ZOOM: ZoomConfig = ZoomConfig::new(0.25..=16.0, 1.15);
/// The zoom from which a texel shows as the square it is.
const SQUARES_FROM: f32 = 6.0;
const PICTURE: Vec2 = Vec2::new(scene::SIZE.x as f32, scene::SIZE.y as f32);

/// The picture, one texel a px at a zoom of 1, in the middle of a pane that is larger.
fn zoomed(ui: &mut Ui, viewport: Option<Size>, fitted: &mut Option<f32>, handle: ImageHandle) {
    let Some(viewport) = viewport else {
        Panel::zstack()
            .id(picture_id())
            .size(SizeSpec::FILL)
            .show(ui, |_| {});
        return;
    };
    if let Some(last) = *fitted {
        // A zoom that is not the one set here is the person's: the picture stays at it.
        if Scroll::zoom(ui, picture_id()) == last {
            fit(ui, viewport, fitted);
        } else {
            *fitted = None;
        }
    }
    let zoom = Scroll::zoom(ui, picture_id());
    let room = Vec2::new(viewport.w, viewport.h) / zoom;
    Scroll::both()
        .id(picture_id())
        .size(SizeSpec::FILL)
        .bar_mode(BarMode::Overlay)
        .zoom_config(ZOOM)
        .show(ui, |ui| {
            Panel::canvas()
                .size((
                    Sizing::fixed(room.x.max(PICTURE.x)),
                    Sizing::fixed(room.y.max(PICTURE.y)),
                ))
                .show(ui, |ui| {
                    let at = 0.5 * (room - PICTURE).max(Vec2::ZERO);
                    let filter = if zoom < SQUARES_FROM {
                        ImageFilter::Linear
                    } else {
                        ImageFilter::Nearest
                    };
                    let picture = Rect::new(at.x, at.y, PICTURE.x, PICTURE.y);
                    ui.add_shape(
                        Shape::rect().at(picture),
                        ImagePaint::new(handle).mag_filter(filter),
                    );
                });
        });
}

/// Zoom so the whole picture shows, and keep it so as the pane changes.
fn fit(ui: &mut Ui, viewport: Size, fitted: &mut Option<f32>) {
    let zoom = (viewport.w / PICTURE.x).min(viewport.h / PICTURE.y);
    let zoom = zoom.clamp(ZOOM.min(), ZOOM.max());
    Scroll::set_zoom(ui, picture_id(), zoom);
    Scroll::set_offset(ui, picture_id(), Vec2::ZERO);
    *fitted = Some(zoom);
}

fn toolbar(ui: &mut Ui, k: Kit, viewport: Option<Size>, fitted: &mut Option<f32>) {
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .padding(M.space.sm)
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let fits = Button::new().label("Fit").selected(fitted.is_some());
            if fits.show(ui).clicked()
                && let Some(viewport) = viewport
            {
                fit(ui, viewport, fitted);
            }
            if Button::new().label("1:1").show(ui).clicked() {
                *fitted = None;
                Scroll::set_zoom(ui, picture_id(), 1.0);
            }
            let zoom = 100.0 * Scroll::zoom(ui, picture_id());
            let zoom = fmt!(ui, "{zoom:.0}%");
            Text::new(zoom)
                .style(&k.t.mono(k.t.ink_dim))
                .size(SizeSpec::FILL_W)
                .show(ui);
            Button::new()
                .id(before_id())
                .label("Hold for before")
                .show(ui);
        });
}

#[cfg(test)]
mod tests {

    use palantir::glam::{UVec2, Vec2};
    use palantir::{AgentWindow, Harness, PointerButton};

    use crate::page::Page;
    use crate::samples::develop::recipe::Recipe;
    use crate::samples::develop::{Develop, tone_view};
    use crate::shell::Shell;

    fn recipe(shell: &mut Shell) -> Recipe {
        shell.app.pages.state::<Develop>().recipe
    }

    /// A press on the curve puts a point there, which follows the pointer; a double click on it
    /// takes it away again.
    #[test]
    fn the_curve_bends_under_the_pointer() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Develop, h.assets());
        h.session(&mut shell).settle().unwrap();
        let area = h.layout_rect(tone_view::curve_id()).unwrap();
        let up = area.center() - Vec2::new(0.0, 30.0);
        h.press(area.center(), PointerButton::Left);
        h.frame_app(&mut shell);
        h.hover(up);
        h.frame_app(&mut shell);
        h.release(PointerButton::Left);
        h.session(&mut shell).settle().unwrap();
        let bent = recipe(&mut shell).curves[0];
        assert_eq!(bent.points().len(), 3);
        // 30 px up of a plane that leaves 8 px at each edge.
        let rise = 0.5 + 30.0 / (area.size.h - 16.0);
        assert!((bent.points()[1] - Vec2::new(0.5, rise)).length() < 1e-4);
        h.double_click(up);
        h.session(&mut shell).settle().unwrap();
        assert_eq!(recipe(&mut shell), Recipe::default());
    }

    /// A look sets every setting at once, and the picture as shot is one of them.
    #[test]
    fn a_look_sets_the_recipe() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Develop, h.assets());
        h.session(&mut shell).settle().unwrap();
        for (label, saturation) in [("Looks", 1.0), ("Silver", 0.0), ("As shot", 1.0)] {
            h.click(label);
            h.session(&mut shell).settle().unwrap();
            assert_eq!(recipe(&mut shell).saturation, saturation, "{label}");
        }
        assert_eq!(recipe(&mut shell), Recipe::default());
    }
}
