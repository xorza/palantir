//! Develop: the picture before and after, on both sides of a handle, and the panel that makes the
//! difference.

use std::ops::RangeInclusive;

use palantir::glam::Vec2;
use palantir::{
    Align, Axis, Border, Button, Canvas, Click, ClipMode, Configure, Fit, ImageHandle, ImagePaint,
    Lens, Material, Paint, Panel, RadioGroup, RadioLook, Rect, RgbaF32, Scroll, Sense, Shape, Size,
    SizeSpec, Sizing, Slider, SliderTheme, Text, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::chart;
use crate::curve::{self, Plane};
use crate::look::{self, GOLD, INK};
use crate::pictures::{Picture, Pictures, Subject};
use crate::recipe::{Channel, Preset, Recipe};

#[derive(Debug)]
pub(crate) struct Develop {
    recipe: Recipe,
    /// Whose curve shows.
    channel: Channel,
    /// The point of that curve the last press took.
    held: Option<usize>,
    /// Where before meets after, of the handle's way across the window.
    split: f32,
}

impl Default for Develop {
    fn default() -> Self {
        Self {
            recipe: Recipe::default(),
            channel: Channel::All,
            held: None,
            split: 0.4,
        }
    }
}

/// What a person does at the picture.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "a few actions wait at most, and a box would allocate at each step of a drag"
)]
pub enum DevelopAction {
    Recipe(Recipe),
    ShowCurve(Channel),
    /// A press on the curve that shows.
    Grab(Plane, Click),
    /// The point the press took goes here.
    Carry(Plane, Vec2),
    Split(f32),
}

impl Develop {
    pub(crate) const fn recipe(&self) -> &Recipe {
        &self.recipe
    }

    pub(crate) fn update(&mut self, action: DevelopAction) {
        let curve = &mut self.recipe.curves[self.channel as usize];
        match action {
            DevelopAction::Recipe(recipe) => self.recipe = recipe,
            DevelopAction::ShowCurve(channel) => self.channel = channel,
            DevelopAction::Grab(plane, press) => self.held = curve.grab(plane, press),
            DevelopAction::Carry(plane, at) => {
                if let Some(held) = self.held {
                    curve.move_point(held, plane.tone(at));
                }
            }
            DevelopAction::Split(split) => self.split = split,
        }
    }

    /// The panel: the curve, the settings and the presets.
    pub(crate) fn show(&self, ui: &mut Ui, pictures: &Pictures) {
        let recipe = self.recipe;
        look::glass(ui, "adjust", (Sizing::fixed(344.0), Sizing::HUG), |ui| {
            Scroll::vertical()
                .size((Sizing::FILL, Sizing::HUG))
                .gap(12.0)
                .show(ui, |ui| {
                    self.channels(ui);
                    let curve = &recipe.curves[self.channel as usize];
                    Panel::zstack()
                        .id_salt("curve")
                        .size((Sizing::FILL, Sizing::fixed(150.0)))
                        .show(ui, |ui| {
                            curve::show(ui, curve, self.channel, pictures.tones());
                        });
                    settings(ui, recipe);
                    presets(ui, recipe, pictures);
                    Button::new()
                        .label("Reset all")
                        .size(SizeSpec::FILL_W)
                        .disabled(recipe == Recipe::default())
                        .show(ui)
                        .on_click(ui, |_| set(Recipe::default()));
                });
        });
    }

    fn channels(&self, ui: &mut Ui) {
        RadioGroup::new(&self.channel)
            .look(RadioLook::Segment(None))
            .axis(Axis::X)
            .size((Sizing::FILL, Sizing::fixed(34.0)))
            .show(ui, |ui, options| {
                for channel in Channel::ALL {
                    options.option(channel).label(channel.label()).show(ui);
                }
            })
            .on_change(ui, |channel| {
                Action::Develop(DevelopAction::ShowCurve(channel))
            });
    }

    /// The picture after, over the one before, right of the handle.
    pub(crate) fn after(&self, ui: &mut Ui, after: ImageHandle) {
        let id = WidgetId::from_hash("first_light::develop::after");
        let Some(size) = ui.tracked_size(id) else {
            Panel::zstack().id(id).size(SizeSpec::FILL).show(ui, |_| {});
            return;
        };
        let from = self.handle_x(size.w);
        Canvas::new()
            .id(id)
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                canvas.at(Vec2::new(from, 0.0), |ui| {
                    Panel::zstack()
                        .size((size.w - from, size.h))
                        .clip(ClipMode::Rect)
                        .show(ui, |ui| {
                            let window = Rect::new(-from, 0.0, size.w, size.h);
                            let picture = ImagePaint::new(after).fit(Fit::Cover);
                            ui.add_shape(Shape::rect().at(window), picture);
                        });
                });
            });
    }

    /// The handle on the line where before meets after, over a slider without colors that takes the
    /// drag and the arrow keys.
    pub(crate) fn handle(&self, ui: &mut Ui) {
        let id = WidgetId::from_hash("first_light::develop::handle");
        chart::show(ui, id, Sense::NONE, |ui, size| {
            let middle = Vec2::new(self.handle_x(size.w), 0.5 * size.h);
            // Clear of the bar and the strip, where the pictures part without it. The glass bends it.
            let ends = [0.1, 0.85].map(|share| Vec2::new(middle.x, share * size.h));
            chart::line(ui, &ends, INK.with_alpha(0.7), 1.5);
            let round = Rect::from_center_size(middle, Size::new(HANDLE, HANDLE));
            let glass = Paint::from(RgbaF32::WHITE.with_alpha(0.05))
                .with_border(Border::new(INK.with_alpha(0.6), 1.5))
                .with_material(Material::glass(LENS));
            ui.add_shape(Shape::circle().at(round), glass);
            for side in [-1.0, 1.0] {
                let arrow = [(9.0, -6.0), (15.0, 0.0), (9.0, 6.0)]
                    .map(|(x, y)| middle + Vec2::new(side * x, y));
                chart::line(ui, &arrow, INK, 2.0);
            }
            let under = middle.y + 0.5 * HANDLE + 14.0;
            for (name, x) in [("Before", -56.0), ("After", 14.0)] {
                let at = Vec2::new(middle.x + x, under);
                ui.add_shape(Shape::text(name, look::SMALL.font()).at_origin(at), INK);
            }
        });
        Panel::zstack()
            .id_salt("split")
            .size(SizeSpec::FILL)
            .child_align(Align::CENTER)
            .show(ui, |ui| {
                Slider::new(self.split, 0.0..=1.0)
                    .id(split_id())
                    .style(&UNSEEN)
                    .size((Sizing::FILL, Sizing::fixed(HANDLE)))
                    .decimals(4)
                    .show(ui)
                    .on_change(ui, |split| Action::Develop(DevelopAction::Split(split)));
            });
    }

    /// The handle's middle in a window `width` wide, where the slider has its knob.
    const fn handle_x(&self, width: f32) -> f32 {
        0.5 * HANDLE + self.split * (width - HANDLE).max(0.0)
    }
}

const HANDLE: f32 = 64.0;
const UNSEEN: SliderTheme = look::unseen(HANDLE);
const LENS: Lens = Lens {
    bezel: 28.0,
    thickness: 40.0,
    refractive_index: 1.5,
    dispersion: 0.06,
    highlight: 0.6,
};

pub(crate) fn split_id() -> WidgetId {
    WidgetId::from_hash("first_light::develop::split")
}

const fn set(recipe: Recipe) -> Action {
    Action::Develop(DevelopAction::Recipe(recipe))
}

fn settings(ui: &mut Ui, now: Recipe) {
    setting(ui, "Exposure", now.exposure, -3.0..=3.0, move |exposure| {
        Recipe { exposure, ..now }
    });
    setting(ui, "Contrast", now.contrast, EITHER_WAY, move |contrast| {
        Recipe { contrast, ..now }
    });
    setting(
        ui,
        "Highlights",
        now.highlights,
        EITHER_WAY,
        move |highlights| Recipe { highlights, ..now },
    );
    setting(ui, "Shadows", now.shadows, EITHER_WAY, move |shadows| {
        Recipe { shadows, ..now }
    });
    setting(ui, "Warmth", now.warmth, EITHER_WAY, move |warmth| Recipe {
        warmth,
        ..now
    });
    setting(
        ui,
        "Saturation",
        now.saturation,
        EITHER_WAY,
        move |saturation| Recipe { saturation, ..now },
    );
}

const EITHER_WAY: RangeInclusive<f64> = -1.0..=1.0;

/// A slider that rests at 0, and what the recipe is with another `value`.
fn setting(
    ui: &mut Ui,
    name: &'static str,
    value: f32,
    range: RangeInclusive<f64>,
    changed: impl Fn(f32) -> Recipe + 'static,
) {
    let shown = if value == 0.0 {
        ui.intern("0.00")
    } else {
        fmt!(ui, "{value:+.2}")
    };
    look::row(ui, name, shown, |ui| {
        Slider::new(value, range)
            .step(0.01)
            .fill_from(0.0)
            .show(ui)
            .on_change(ui, move |value| set(changed(value)));
    });
}

/// Each preset as it makes the picture, the one that stands ringed.
fn presets(ui: &mut Ui, now: Recipe, pictures: &Pictures) {
    Panel::hstack()
        .id_salt("presets")
        .size(SizeSpec::FILL_W)
        .gap(10.0)
        .show(ui, |ui| {
            for preset in Preset::ALL {
                Panel::vstack()
                    .id_salt(preset)
                    .size(SizeSpec::FILL_W)
                    .gap(5.0)
                    .child_align(Align::TOP)
                    .sense(Sense::CLICK)
                    .show(ui, |ui| {
                        Canvas::new()
                            .size((Sizing::FILL, Sizing::fixed(46.0)))
                            .show(ui, |canvas| {
                                let ui = canvas.ui();
                                let area = || Shape::rect().corners(8.0);
                                if let Picture::Shown(handle) = pictures.of(Subject::Preset(preset))
                                {
                                    let picture = ImagePaint::new(handle).fit(Fit::Cover);
                                    ui.add_shape(area(), picture);
                                }
                                if now == preset.recipe() {
                                    ui.add_shape(area(), Border::new(GOLD, 2.0));
                                }
                            });
                        Text::new(preset.label()).style(&look::SMALL).show(ui);
                    })
                    .response
                    .on_click(ui, move |_| set(preset.recipe()));
            }
        });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::glam::{UVec2, Vec2};
    use palantir::internals::headless_test_gpu;
    use palantir::{AgentWindow, Harness, HarnessDepth, Key, PointerButton, SrgbaU8};

    use crate::curve;
    use crate::develop::split_id;
    use crate::first_light::FirstLight;
    use crate::night::NightAction;
    use crate::pictures::Subject;
    use crate::recipe::Recipe;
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
        let area = h.layout_rect(curve::id()).unwrap();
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
        let out = Subject::Node(app.board().graph.out().step.id);
        let image = |app: &FirstLight, subject| app.pictures().image(subject).cloned();
        let print = image(&app, Subject::Print).unwrap();
        let stacked = image(&app, out).unwrap();
        for (ours, theirs) in print.texels().iter().zip(stacked.texels()) {
            for (a, b) in [(ours.r, theirs.r), (ours.g, theirs.g), (ours.b, theirs.b)] {
                assert!(a.abs_diff(b) <= 1, "{ours:?} for {theirs:?}");
            }
        }
        h.click("Silver");
        app.rest(&mut h);
        let silver = image(&app, Subject::Print).unwrap();
        let same = silver == print;
        assert!(!same, "the print follows the recipe");
        assert!(silver.texels().iter().all(|texel| texel.r == texel.b));
        let same = image(&app, out).unwrap() == stacked;
        assert!(same, "a recipe leaves the picture it develops");

        let mut seek = |hour| {
            let seek = NightAction::Seek(hour);
            app.night_mut().update(seek, Duration::ZERO);
            app.rest(&mut h);
            [Subject::Print, out].map(|subject| image(&app, subject))
        };
        assert!(seek(0.0).iter().all(Option::is_none));
        let [silver_at_dawn, at_dawn] = seek(8.0).map(Option::unwrap);
        let same = silver_at_dawn == silver || at_dawn == stacked;
        assert!(!same, "both follow the light");
    }

    /// A preset sets every setting at once, and Reset all brings the picture back as it came.
    #[test]
    fn a_preset_sets_the_recipe() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Develop, h.assets());
        app.rest(&mut h);
        for (label, saturation) in [
            ("Silver", -1.0),
            ("Reset all", 0.0),
            ("Silver", -1.0),
            ("Plain", 0.0),
        ] {
            h.click(label);
            app.rest(&mut h);
            assert_eq!(recipe(&app).saturation, saturation, "{label}");
        }
        assert_eq!(recipe(&app), Recipe::default());
    }

    /// Before stands left of the handle and after right of it, wherever it is dragged: Silver, which has
    /// no color, meets the picture as it came there. An arrow moves the handle too.
    #[test]
    fn the_handle_parts_before_from_after() {
        let gpu = headless_test_gpu();
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .depth(HarnessDepth::gpu(gpu.handles()))
            .actions()
            .build();
        let mut app = FirstLight::open(View::Develop, h.assets());
        app.rest(&mut h);
        h.click("Silver");
        app.rest(&mut h);
        let band = h.layout_rect(split_id()).unwrap();
        for edge in [500_u16, 300] {
            h.press(
                Vec2::new(f32::from(edge), band.center().y),
                PointerButton::Left,
            );
            h.frame_app(&mut app);
            h.release(PointerButton::Left);
            let shot = h.session(&mut app).shot(None).unwrap();
            let row = &shot.image().texels()[200 * 1000..][..600];
            let gray = |texel: &SrgbaU8| texel.r.abs_diff(texel.b) <= 2;
            let edge = usize::from(edge);
            assert!(row[edge + 4..].iter().all(gray), "after, right of {edge}");
            let colored = row[edge - 100..edge - 4]
                .iter()
                .filter(|texel| !gray(texel));
            assert!(colored.count() > 50, "before, left of {edge}");
        }
        let before = app.develop().split;
        h.key(Key::ArrowRight);
        h.frame_app(&mut app);
        assert!((app.develop().split - before - 0.01).abs() < 1e-5);
    }
}
