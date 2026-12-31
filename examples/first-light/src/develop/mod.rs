//! Develop: a raw picture and the panes that develop it, each setting shown in the frame it moves.

mod curve;
mod print;
mod recipe;
mod tone_view;

use std::ops::RangeInclusive;

use palantir::glam::Vec2;
use palantir::widget::Recorder;
use palantir::{
    Align, Assets, BarMode, Button, Canvas, Click, ColorButton, ColorPicker, Configure, DockDrop,
    DockOperation, DockState, DockTabs, DockView, ImageFilter, ImageHandle, ImagePaint,
    InternedStr, Modifiers, Panel, Rect, RgbaF32, Scroll, ScrollInput, Shape, Size, SizeSpec,
    Sizing, Slider, SplitHalf, SplitSide, SplitSize, TabbedView, Text, TextWrap, UiCommands,
    VAlign, WidgetId, ZoomConfig, ZoomFactor, fmt,
};

use crate::action::{Action, Ui};
use crate::develop::curve::Curve;
use crate::develop::print::Print;
use crate::develop::recipe::{Channel, RawTexel, Recipe, RecipeChange};
use crate::develop::tone_view::{Plane, ToneView};
use crate::look::{Look, M};
use crate::process::lab::Finished;
use crate::process::plate;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Pane {
    Picture,
    Tones,
    Adjust,
    Presets,
    Curve,
}

impl Pane {
    const fn label(self) -> &'static str {
        match self {
            Self::Picture => "Picture",
            Self::Tones => "Tones",
            Self::Adjust => "Adjust",
            Self::Presets => "Presets",
            Self::Curve => "Curve",
        }
    }
}

/// What a person does at the picture.
#[derive(Clone, Copy, Debug)]
pub enum DevelopAction {
    Dock(DockOperation<Pane>),
    /// The recipe's setting takes a value.
    Set(RecipeChange),
    /// Every setting as the preset has them.
    Preset(&'static Preset),
    /// Show the curve of the channel at this place of [`Channel::ALL`].
    ShowCurve(usize),
    /// A press on the curve that shows.
    Grab(Plane, Click),
    /// The point the press took goes here.
    Carry(Plane, Vec2),
    /// The wheel or a pinch over the picture, which a zoom lets go of its pane.
    Scroll(ScrollInput),
    /// Zoom the picture to its pane.
    Fit,
    /// Show the picture texel for pixel.
    Actual,
}

#[derive(Debug)]
pub(crate) struct Develop {
    dock: DockState<Pane>,
    recipe: Recipe,
    /// `None` while there is no picture to develop.
    prints: Option<Prints>,
    /// Of the plate the prints are made from.
    revision: u64,
    /// The channel whose curve shows.
    channel: usize,
    tones: ToneView,
    /// The picture's zoom fits it to its pane, until the person zooms.
    fitted: bool,
}

/// The picture as the recipe develops it, and as it came, for a look at it before: two, so the
/// button that holds the first back shows the other at once.
#[derive(Debug)]
struct Prints {
    raw: Vec<RawTexel>,
    developed: Print,
    stacked: Print,
}

impl Default for Develop {
    fn default() -> Self {
        Self {
            dock: arranged(),
            recipe: Recipe::default(),
            prints: None,
            revision: Finished::default().revision,
            channel: 0,
            tones: ToneView::default(),
            fitted: true,
        }
    }
}

impl Develop {
    /// Develop what the graph finished last by the recipe as it is now.
    pub(crate) fn follow(&mut self, assets: &mut Assets, finished: &Finished) {
        let is_new = self.revision != finished.revision;
        self.revision = finished.revision;
        let Some(plate) = &finished.plate else {
            self.prints = None;
            return;
        };
        let prints = self.prints.get_or_insert_with(|| Prints {
            raw: Vec::new(),
            developed: Print::new(assets),
            stacked: Print::new(assets),
        });
        if is_new {
            prints.raw.clear();
            prints.raw.extend(plate.colors().map(RawTexel::of));
            prints.developed.spoil();
            prints.stacked.spoil();
        }
        prints.developed.follow(assets, &prints.raw, &self.recipe);
        prints
            .stacked
            .follow(assets, &prints.raw, &Recipe::default());
    }

    pub(crate) fn update(&mut self, action: DevelopAction, commands: &mut UiCommands) {
        match action {
            DevelopAction::Dock(operation) => self.dock.apply(operation),
            DevelopAction::Set(change) => self.recipe.set(change),
            DevelopAction::Preset(preset) => self.recipe = (preset.recipe)(),
            DevelopAction::ShowCurve(channel) => self.channel = channel,
            DevelopAction::Grab(plane, press) => {
                let curve = &mut self.recipe.curves[self.channel];
                self.tones.grab(curve, plane, press);
            }
            DevelopAction::Carry(plane, at) => {
                let curve = &mut self.recipe.curves[self.channel];
                self.tones.carry(curve, plane, at);
            }
            DevelopAction::Scroll(scroll) => {
                let zooms = scroll.mods.contains(Modifiers::CTRL);
                self.fitted &= !zooms && scroll.delta.zoom == ZoomFactor::ONE;
            }
            DevelopAction::Fit => self.fitted = true,
            DevelopAction::Actual => {
                self.fitted = false;
                Scroll::set_zoom(commands, picture_id(), 1.0);
            }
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
    dock.apply(DockOperation::OpenTab { tab: Pane::Presets });
    dock.apply(DockOperation::ActivateTab { tab: Pane::Adjust });
    dock
}

fn picture_id() -> WidgetId {
    WidgetId::from_hash("first_light::develop::picture")
}

fn before_id() -> WidgetId {
    WidgetId::from_hash("first_light::develop::before")
}

pub(crate) fn show(ui: &mut Ui, state: &Develop) {
    let look = ui.theme_part::<Look>();
    // Held, the button shows the picture as it came.
    let before = ui.response_for(before_id()).is_pressed();
    let mut panes = Panes {
        look: &look,
        state,
        print: state.prints.as_ref().map(|prints| {
            if before {
                &prints.stacked
            } else {
                &prints.developed
            }
        }),
    };
    DockView::new(&state.dock)
        .min_pane(110.0)
        .show(ui, &mut panes)
        .on_event(ui, |operation| {
            Action::Develop(DevelopAction::Dock(operation))
        });
}

#[derive(Debug)]
struct Panes<'a> {
    look: &'a Look,
    state: &'a Develop,
    /// The one that shows.
    print: Option<&'a Print>,
}

impl DockTabs for Panes<'_> {
    type Tab = Pane;

    type Action = Action;

    fn label(&mut self, ui: &mut Recorder, tab: Pane) -> InternedStr {
        ui.intern(tab.label())
    }

    fn is_closable(&mut self, _tab: Pane) -> bool {
        false
    }

    fn body(&mut self, ui: &mut Ui, tab: Pane, _size: Option<Size>) {
        match tab {
            Pane::Picture => self.picture(ui),
            Pane::Tones => {
                if let Some(print) = self.print {
                    tone_view::histogram(ui, self.look, print.tones());
                }
            }
            Pane::Adjust => settings(ui, |ui| self.adjust(ui)),
            Pane::Presets => settings(ui, |ui| self.presets(ui)),
            Pane::Curve => self.curve(ui),
        }
    }
}

impl Panes<'_> {
    fn picture(&self, ui: &mut Ui) {
        let Some(print) = self.print else {
            Text::new("No picture yet. What comes to Out in Process is developed here.")
                .style(&self.look.text.dim)
                .margin(M.space.lg)
                .text_wrap(TextWrap::WrapWithOverflow)
                .show(ui);
            return;
        };
        let handle = print.handle().clone();
        let fitted = self.state.fitted;
        let look = self.look;
        Panel::vstack().size(SizeSpec::FILL).show(ui, |ui| {
            let viewport = ui.tracked_size(picture_id());
            zoomed(ui, viewport, fitted, handle);
            toolbar(ui, look, fitted);
        });
    }

    fn adjust(&self, ui: &mut Ui) {
        let look = self.look;
        let recipe = &self.state.recipe;
        setting(
            ui,
            look,
            "Exposure",
            recipe.exposure,
            RecipeChange::Exposure,
            STOPS,
        );
        setting(
            ui,
            look,
            "Contrast",
            recipe.contrast,
            RecipeChange::Contrast,
            EITHER_WAY,
        );
        setting(
            ui,
            look,
            "Highlights",
            recipe.highlights,
            RecipeChange::Highlights,
            EITHER_WAY,
        );
        setting(
            ui,
            look,
            "Shadows",
            recipe.shadows,
            RecipeChange::Shadows,
            EITHER_WAY,
        );
        setting(
            ui,
            look,
            "Warmth",
            recipe.warmth,
            RecipeChange::Warmth,
            EITHER_WAY,
        );
        setting(
            ui,
            look,
            "Saturation",
            recipe.saturation,
            RecipeChange::Saturation,
            0.0..=2.0,
        );
        let tint = recipe.tint;
        row(ui, look, "Tint", |ui| {
            ColorButton::new(ColorPicker::new(tint).alpha(true))
                .show(ui)
                .on_change(ui, |tint| {
                    Action::Develop(DevelopAction::Set(RecipeChange::Tint(tint)))
                });
        });
    }

    fn presets(&self, ui: &mut Ui) {
        Panel::wrap_hstack()
            .size(SizeSpec::FILL_W)
            .gap(M.space.sm)
            .line_gap(M.space.sm)
            .show(ui, |ui| {
                for preset in &PRESETS {
                    let picked = self.state.recipe == (preset.recipe)();
                    Button::new()
                        .label(preset.name)
                        .selected(picked)
                        .show(ui)
                        .on_click(ui, |_| Action::Develop(DevelopAction::Preset(preset)));
                }
            });
    }

    fn curve(&self, ui: &mut Ui) {
        let look = self.look;
        let Develop {
            channel,
            recipe,
            tones,
            ..
        } = self.state;
        TabbedView::new(*channel, &Channel::ALL, |channel| channel.label())
            .size(SizeSpec::FILL)
            .show(ui, |ui, idx| {
                tones.curve(ui, look, &recipe.curves[idx], Channel::ALL[idx]);
            })
            .response
            .on_change(ui, |channel| {
                Action::Develop(DevelopAction::ShowCurve(channel))
            });
    }
}

/// A pane of rows, which scrolls where it is too low for them.
fn settings(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Scroll::vertical()
        .id_salt("settings")
        .size(SizeSpec::FILL)
        .bar_mode(BarMode::Overlay)
        .padding(M.space.lg)
        .gap(M.space.md)
        .show(ui, body);
}

const STOPS: RangeInclusive<f64> = -3.0..=3.0;
const EITHER_WAY: RangeInclusive<f64> = -1.0..=1.0;

/// A slider between its name and its value, both of one width in every row.
fn setting(
    ui: &mut Ui,
    look: &Look,
    label: &'static str,
    value: f32,
    change: fn(f32) -> RecipeChange,
    range: RangeInclusive<f64>,
) {
    row(ui, look, label, |ui| {
        Slider::new(value, range)
            .step(0.01)
            .size(SizeSpec::FILL_W)
            .show(ui)
            .on_change(ui, move |value| {
                Action::Develop(DevelopAction::Set(change(value)))
            });
        // No sign on a zero that is one.
        let shown = if value.abs() < 0.005 { 0.0 } else { value };
        let shown = fmt!(ui, "{shown:.2}");
        Text::new(shown)
            .style(&look.text.mono.with_color(look.ink_dim))
            .size((40.0, Sizing::HUG))
            .text_align(Align::RIGHT)
            .show(ui);
    });
}

fn row(ui: &mut Ui, look: &Look, label: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .id_salt(label)
        .size(SizeSpec::FILL_W)
        .gap(M.space.md)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new(label)
                .style(&look.text.dim)
                .size((76.0, Sizing::HUG))
                .show(ui);
            body(ui);
        });
}

#[derive(Debug)]
pub struct Preset {
    name: &'static str,
    recipe: fn() -> Recipe,
}

const PRESETS: [Preset; 5] = [
    Preset {
        name: "As stacked",
        recipe: Recipe::default,
    },
    Preset {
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
    Preset {
        name: "Glacier",
        recipe: || Recipe {
            exposure: -0.4,
            warmth: -0.7,
            highlights: -0.4,
            shadows: 0.3,
            saturation: 0.85,
            ..Recipe::default()
        },
    },
    Preset {
        name: "Faded",
        recipe: || Recipe {
            exposure: 0.5,
            contrast: -0.4,
            curves: faded(),
            saturation: 0.7,
            ..Recipe::default()
        },
    },
    Preset {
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
const PICTURE: Vec2 = Vec2::new(plate::SIZE.x as f32, plate::SIZE.y as f32);

/// The picture, one texel a px at a zoom of 1, in the middle of a pane that is larger.
fn zoomed(ui: &mut Ui, viewport: Option<Size>, fitted: bool, handle: ImageHandle) {
    let Some(viewport) = viewport else {
        Panel::zstack()
            .id(picture_id())
            .size(SizeSpec::FILL)
            .show(ui, |_| {});
        return;
    };
    let mut scroll = Scroll::both()
        .id(picture_id())
        .size(SizeSpec::FILL)
        .bar_mode(BarMode::Overlay)
        .zoom_config(ZOOM);
    let zoom = if fitted {
        let zoom = fitting(viewport);
        scroll = scroll.held_at(Vec2::ZERO, zoom);
        zoom
    } else {
        Scroll::zoom(ui, picture_id())
    };
    let room = Vec2::new(viewport.w, viewport.h) / zoom;
    scroll
        .show(ui, |ui| {
            Canvas::new()
                .size((room.x.max(PICTURE.x), room.y.max(PICTURE.y)))
                .show(ui, |canvas| {
                    let at = 0.5 * (room - PICTURE).max(Vec2::ZERO);
                    let filter = if zoom < SQUARES_FROM {
                        ImageFilter::Linear
                    } else {
                        ImageFilter::Nearest
                    };
                    let picture = Rect::new(at.x, at.y, PICTURE.x, PICTURE.y);
                    canvas.ui().add_shape(
                        Shape::rect().at(picture),
                        ImagePaint::new(handle).mag_filter(filter),
                    );
                });
        })
        .response
        .on_scroll(ui, |scroll| Action::Develop(DevelopAction::Scroll(scroll)));
}

/// The zoom at which the whole picture shows in `viewport`.
fn fitting(viewport: Size) -> f32 {
    let zoom = (viewport.w / PICTURE.x).min(viewport.h / PICTURE.y);
    zoom.clamp(ZOOM.min(), ZOOM.max())
}

fn toolbar(ui: &mut Ui, look: &Look, fitted: bool) {
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .padding(M.space.sm)
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Button::new()
                .label("Fit")
                .selected(fitted)
                .show(ui)
                .on_click(ui, |_| Action::Develop(DevelopAction::Fit));
            Button::new()
                .label("1:1")
                .show(ui)
                .on_click(ui, |_| Action::Develop(DevelopAction::Actual));
            let zoom = 100.0 * Scroll::zoom(ui, picture_id());
            let zoom = fmt!(ui, "{zoom:.0}%");
            Text::new(zoom)
                .style(&look.text.mono.with_color(look.ink_dim))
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
    use std::time::Duration;

    use palantir::glam::{UVec2, Vec2};
    use palantir::{AgentWindow, Harness, PointerButton};

    use crate::develop::recipe::Recipe;
    use crate::develop::tone_view;
    use crate::first_light::FirstLight;
    use crate::night::NightAction;
    use crate::view::View;

    fn recipe(app: &FirstLight) -> Recipe {
        app.develop().recipe
    }

    /// A press on the curve puts a point there, which follows the pointer; a double click on it
    /// takes it away again.
    #[test]
    fn the_curve_bends_under_the_pointer() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Develop, h.assets());
        h.session(&mut app).settle().unwrap();
        let area = h.layout_rect(tone_view::curve_id()).unwrap();
        let up = area.center() - Vec2::new(0.0, 30.0);
        h.press(area.center(), PointerButton::Left);
        h.frame_app(&mut app);
        h.hover(up);
        h.frame_app(&mut app);
        h.release(PointerButton::Left);
        h.session(&mut app).settle().unwrap();
        let bent = recipe(&app).curves[0];
        assert_eq!(bent.points().len(), 3);
        // 30 px up of a plane that leaves 8 px at each edge.
        let rise = 0.5 + 30.0 / (area.size.h - 16.0);
        assert!((bent.points()[1] - Vec2::new(0.5, rise)).length() < 1e-4);
        h.double_click(up);
        h.session(&mut app).settle().unwrap();
        assert_eq!(recipe(&app), Recipe::default());
    }

    /// The picture opens as Process shows it, to the last bit but one, as the tables have steps; it
    /// follows the recipe, and the one as it came stays by it for the button to show. With nothing
    /// taken there is none, and with more light both are others.
    #[test]
    fn the_prints_follow_the_graph_and_the_recipe() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Develop, h.assets());
        app.rest(&mut h);
        let plate = app.process().finished().plate.as_ref().unwrap();
        let shown = app.develop().prints.as_ref().unwrap().developed.image();
        for (ours, theirs) in shown.texels().iter().zip(plate.image(1).texels()) {
            for (a, b) in [(ours.r, theirs.r), (ours.g, theirs.g), (ours.b, theirs.b)] {
                assert!(a.abs_diff(b) <= 1, "{ours:?} for {theirs:?}");
            }
        }
        let tones = |app: &FirstLight| {
            let prints = app.develop().prints.as_ref().unwrap();
            [&prints.developed, &prints.stacked].map(|print| *print.tones())
        };
        let [developed, stacked] = tones(&app);
        assert_eq!(developed, stacked);
        h.click("Presets");
        h.session(&mut app).settle().unwrap();
        h.click("Silver");
        h.frame_app(&mut app);
        let [developed, after] = tones(&app);
        assert_eq!(after, stacked);
        assert_eq!(developed[0], developed[2], "no color is left");
        assert_ne!(developed, stacked);

        let mut seek = |hour| {
            let seek = NightAction::Seek(hour);
            app.night_mut().update(seek, Duration::ZERO);
            app.rest(&mut h);
            app.develop().prints.is_some().then(|| tones(&app))
        };
        assert_eq!(seek(0.0), None);
        let [silver, at_dawn] = seek(8.0).unwrap();
        assert_ne!(silver, developed);
        assert_ne!(at_dawn, stacked);
    }

    /// A preset sets every setting at once, and the picture as it came is one of them.
    #[test]
    fn a_preset_sets_the_recipe() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Develop, h.assets());
        app.rest(&mut h);
        for (label, saturation) in [("Presets", 1.0), ("Silver", 0.0), ("As stacked", 1.0)] {
            h.click(label);
            app.rest(&mut h);
            assert_eq!(recipe(&app).saturation, saturation, "{label}");
        }
        assert_eq!(recipe(&app), Recipe::default());
    }
}
