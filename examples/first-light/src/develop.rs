//! Develop: the picture before and after, on both sides of a handle, and the panel that makes the
//! difference.

use palantir::glam::Vec2;
use palantir::widget::{AxisKeys, Recorder, Travel};
use palantir::{
    Align, Axis, Border, Button, Canvas, Chrome, Click, ClipMode, Configure, Drag, DragPhase, Fit,
    ImageHandle, ImagePaint, Key, KeyPress, Lens, Material, Paint, Panel, PointerButton,
    RadioGroup, RadioLook, Rect, RgbaF32, Scroll, Shape, Sizing, Slider, Text, WidgetId, fmt,
};

use crate::chart;
use crate::curve::{self, Plane};
use crate::look::{self, GOLD, INK};
use crate::pictures::{Picture, Pictures, Subject};
use crate::recipe::{Channel, Preset, Recipe, Setting};

pub(crate) const SPLIT_ID: WidgetId = WidgetId::named("first_light::develop::split");

/// What the view records into.
pub(crate) type Ui = palantir::Ui<DevelopAction>;

#[derive(Debug)]
pub(crate) struct Develop {
    recipe: Recipe,
    /// Whose curve shows.
    channel: Channel,
    /// The point of that curve the last press took.
    held: Option<usize>,
    /// Where before meets after, 0 to 1 of the handle's way.
    split: f32,
    /// Where that was as the handle's drag began.
    lifted: f32,
}

impl Default for Develop {
    fn default() -> Self {
        Self {
            recipe: Recipe::default(),
            channel: Channel::All,
            held: None,
            split: 0.55,
            lifted: 0.0,
        }
    }
}

/// What a person does at the picture.
#[derive(Clone, Copy, Debug)]
pub enum DevelopAction {
    /// By a preset's recipe, in place of all that is set.
    Develop(Preset),
    Set(Setting, f32),
    ShowCurve(Channel),
    /// A press on the curve that shows.
    Grab(Plane, Click),
    /// The point the press took goes here.
    Carry(Plane, Vec2),
    /// A step of a drag of the handle, which has `way` px to go.
    Slide {
        drag: Drag,
        way: f32,
    },
    /// A key pressed on the handle.
    Key(KeyPress),
}

impl Develop {
    pub(crate) const fn recipe(&self) -> &Recipe {
        &self.recipe
    }

    pub(crate) fn update(&mut self, action: DevelopAction) {
        let curve = &mut self.recipe.curves[self.channel as usize];
        match action {
            // A press still down holds a point of the curve that goes.
            DevelopAction::Develop(preset) => {
                self.recipe = preset.recipe();
                self.held = None;
            }
            DevelopAction::ShowCurve(channel) => {
                self.channel = channel;
                self.held = None;
            }
            DevelopAction::Set(setting, value) => *self.recipe.setting_mut(setting) = value,
            DevelopAction::Grab(plane, press) => self.held = curve.grab(plane, press),
            DevelopAction::Carry(plane, at) => {
                if let Some(held) = self.held {
                    curve.move_point(held, plane.tone(at));
                }
            }
            DevelopAction::Slide { drag, way } => {
                if drag.phase == DragPhase::Started {
                    self.lifted = self.split;
                }
                self.split = (self.lifted + drag.travel.x / way).clamp(0.0, 1.0);
            }
            DevelopAction::Key(press) => {
                let split = match AxisKeys::SPLITTER_X.travel(press) {
                    Some(Travel::Steps(steps)) => self.split + 0.01 * steps as f32,
                    Some(Travel::Pages(pages)) => self.split + 0.1 * pages as f32,
                    Some(Travel::Start) => 0.0,
                    Some(Travel::End) => 1.0,
                    None => return,
                };
                self.split = split.clamp(0.0, 1.0);
            }
        }
    }

    /// The panel: the curve, the settings and the presets.
    pub(crate) fn show(&self, ui: &mut Ui, pictures: &Pictures) {
        let mut recipe = self.recipe;
        look::glass(ui, "adjust", (Sizing::fixed(PANEL_W), Sizing::HUG), |ui| {
            Scroll::vertical()
                .width(Sizing::FILL)
                .gap(12.0)
                .show(ui, |ui| {
                    self.channels(ui);
                    let curve = &recipe.curves[self.channel as usize];
                    Panel::zstack()
                        .size((Sizing::FILL, Sizing::fixed(150.0)))
                        .show(ui, |ui| {
                            curve::show(ui, curve, self.channel, pictures.tones());
                        });
                    settings(ui, &mut recipe);
                    presets(ui, &recipe, pictures);
                    Button::new("Reset all")
                        .width(Sizing::FILL)
                        .disabled(recipe == Recipe::default())
                        .show(ui)
                        .on_click(ui, |_| DevelopAction::Develop(Preset::Plain));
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
            .on_change(ui, DevelopAction::ShowCurve);
    }

    /// The picture after, over the one before, right of the handle.
    pub(crate) fn after(&self, ui: &mut Recorder, after: ImageHandle) {
        let id = WidgetId::from_hash("first_light::develop::after");
        let Some(size) = ui.tracked_size(id) else {
            Panel::zstack().id(id).size(Sizing::FILL).show(ui, |_| {});
            return;
        };
        let from = self.handle_x(size.w);
        Canvas::new().id(id).size(Sizing::FILL).show(ui, |canvas| {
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

    /// The handle on the line where before meets after: it goes where it is dragged, and by a
    /// splitter's keys, an arrow a hundredth of its way.
    pub(crate) fn handle(&self, ui: &mut Ui) {
        let id = WidgetId::from_hash("first_light::develop::handle");
        let Some(size) = ui.tracked_size(id) else {
            Panel::zstack().id(id).size(Sizing::FILL).show(ui, |_| {});
            return;
        };
        let middle = Vec2::new(self.handle_x(size.w), 0.5 * size.h);
        Canvas::new().id(id).size(Sizing::FILL).show(ui, |canvas| {
            let ui = canvas.ui();
            // Between the bar and the strip. The glass bends it.
            let ends = [84.0, size.h - 124.0].map(|y| Vec2::new(middle.x, y));
            chart::line(ui, &ends, INK.with_alpha(0.7), 1.5);
            let under = middle.y + 0.5 * HANDLE + 14.0;
            for (name, x) in [("Before", -56.0), ("After", 14.0)] {
                let at = Vec2::new(middle.x + x, under);
                ui.add_shape(Shape::text(name, look::SMALL.font()).at_origin(at), INK);
            }
            canvas.at(middle - Vec2::splat(0.5 * HANDLE), |ui| {
                knob(ui, way(size.w));
            });
        });
    }

    /// The handle's middle in a window `width` wide.
    const fn handle_x(&self, width: f32) -> f32 {
        0.5 * HANDLE + self.split * way(width)
    }
}

const HANDLE: f32 = 64.0;
const LENS: Lens = Lens {
    bezel: 28.0,
    thickness: 40.0,
    refractive_index: 1.5,
    dispersion: 0.06,
    highlight: 0.6,
};
const PANEL_W: f32 = 344.0;

/// How far the handle goes in a window `width` wide: up to the panel, under which none could take it.
const fn way(width: f32) -> f32 {
    /// Of the window, right of the panel.
    const EDGE: f32 = 20.0;
    (width - PANEL_W - EDGE - HANDLE).max(1.0)
}

/// The round glass, which goes `way` px from one end to the other.
fn knob(ui: &mut Ui, way: f32) {
    let glass = Paint::from(RgbaF32::WHITE.with_alpha(0.05))
        .with_border(Border::new(INK.with_alpha(0.6), 1.5))
        .with_material(Material::glass(LENS));
    Canvas::new()
        .id(SPLIT_ID)
        .size(HANDLE)
        // Round, for the ring the keyboard's focus draws along it.
        .chrome(Chrome::rounded(RgbaF32::TRANSPARENT, 0.5 * HANDLE))
        .focusable(true)
        .input_scope(AxisKeys::SPLITTER_X.scope())
        .show(ui, |canvas| {
            let ui = canvas.ui();
            ui.add_shape(Shape::circle(), glass);
            for side in [-1.0, 1.0] {
                let arrow = [(9.0, -6.0), (15.0, 0.0), (9.0, 6.0)]
                    .map(|(x, y)| Vec2::splat(0.5 * HANDLE) + Vec2::new(side * x, y));
                chart::line(ui, &arrow, INK, 2.0);
            }
            for key in [Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End] {
                ui.on_key(key, DevelopAction::Key);
            }
        })
        .on_drag(ui, PointerButton::Left, move |drag| DevelopAction::Slide {
            drag,
            way,
        });
}

/// A slider for each setting, with how far it went and which way.
fn settings(ui: &mut Ui, now: &mut Recipe) {
    for setting in Setting::ALL {
        let value = *now.setting_mut(setting);
        let shown = if value == 0.0 {
            ui.intern("0.00")
        } else {
            fmt!(ui, "{value:+.2}")
        };
        look::row(ui, setting.label(), shown, |ui| {
            Slider::new(value, -setting.reach()..=setting.reach())
                .step(0.01)
                .fill_from(0.0)
                .show(ui)
                .on_change(ui, move |value| DevelopAction::Set(setting, value));
        });
    }
}

/// Each preset as it makes the picture, the one that stands ringed.
fn presets(ui: &mut Ui, now: &Recipe, pictures: &Pictures) {
    Panel::hstack()
        .width(Sizing::FILL)
        .gap(10.0)
        .show(ui, |ui| {
            for preset in Preset::ALL {
                Panel::vstack()
                    .id_salt(preset)
                    .width(Sizing::FILL)
                    .gap(5.0)
                    .child_align(Align::TOP)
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
                                if *now == preset.recipe() {
                                    ui.add_shape(area(), Border::new(GOLD, 2.0));
                                }
                            });
                        Text::new(preset.label()).style(&look::SMALL).show(ui);
                    })
                    .on_click(ui, move |_| DevelopAction::Develop(preset));
            }
        });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::glam::{UVec2, Vec2};
    use palantir::internals::headless_test_gpu;
    use palantir::{
        AgentWindow, Harness, HarnessDepth, Key, PointerButton, Shortcut, ShortcutMods, Size,
        SrgbaU8, TextShaper,
    };

    use crate::app::{FirstLight, View};
    use crate::curve::{self, Curve, Plane};
    use crate::develop::{Develop, DevelopAction, SPLIT_ID};
    use crate::night::NightAction;
    use crate::pictures::Subject;
    use crate::recipe::{Channel, Preset, Recipe};

    fn recipe(app: &FirstLight) -> Recipe {
        app.develop().recipe
    }

    /// A press on the curve puts a point there, which follows the pointer; a double click on it
    /// takes it away again.
    #[test]
    fn the_curve_bends_under_the_pointer() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .shaper(TextShaper::mono())
            .actions()
            .build();
        let mut app = FirstLight::open(View::Develop, h.assets());
        h.session(&mut app).settle().unwrap();
        let area = h.layout_rect(curve::ID).unwrap();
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
            .shaper(TextShaper::mono())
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
            .shaper(TextShaper::mono())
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
    /// no color, meets the picture as it came there. A splitter's keys move the handle too.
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
        for edge in [500_u16, 300] {
            let handle = h.layout_rect(SPLIT_ID).unwrap();
            // Off its middle, which keeps its way from the pointer.
            let (held, to) = (Vec2::splat(10.0), Vec2::new(f32::from(edge), 340.0));
            h.press(handle.center() + held, PointerButton::Left);
            h.frame_app(&mut app);
            h.drag_to(to + held);
            h.frame_app(&mut app);
            h.release(PointerButton::Left);
            let shot = h.session(&mut app).screenshot(None).unwrap();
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
        let shift = |key| Shortcut::new(ShortcutMods::SHIFT, key);
        let ctrl = |key| Shortcut::new(ShortcutMods::CTRL, key);
        for (press, split) in [
            (Key::Home.into(), 0.0),
            (shift(Key::ArrowRight), 0.1),
            (ctrl(Key::ArrowRight), 0.1),
            (Key::ArrowLeft.into(), 0.09),
            (Key::End.into(), 1.0),
            (Key::ArrowRight.into(), 1.0),
        ] {
            h.key(press);
            h.frame_app(&mut app);
            let now = app.develop().split;
            assert!((now - split).abs() < 1e-6, "{press:?}: {now}");
        }

        // Pulled as far as it goes it stops at the panel: 1000 less 344, 20 at the edge and its half.
        for (to, x) in [(990.0, 604.0), (0.0, 32.0)] {
            h.press(SPLIT_ID, PointerButton::Left);
            h.frame_app(&mut app);
            h.drag_to(Vec2::new(to, 340.0));
            h.session(&mut app).settle().unwrap();
            h.release(PointerButton::Left);
            h.session(&mut app).settle().unwrap();
            assert_eq!(h.layout_rect(SPLIT_ID).unwrap().center().x, x);
        }
    }

    /// A preset picked while a press holds a point of the curve, as a key on Reset all sets one, lets go
    /// of it: the rest of the drag moves nothing. So does a change to another channel's curve.
    #[test]
    fn a_held_point_goes_with_its_curve() {
        for ends in [
            DevelopAction::Develop(Preset::Plain),
            DevelopAction::ShowCurve(Channel::Red),
        ] {
            let mut develop = Develop::default();
            let curve = &mut develop.recipe.curves[0];
            // As many as it takes, so the last point has the last place there is.
            let mut tone = 0.1;
            while curve.insert(Vec2::splat(tone)).is_some() {
                tone += 0.1;
            }
            assert_eq!(curve.points().len(), Curve::POINTS_MAX);
            develop.held = Some(Curve::POINTS_MAX - 1);
            develop.update(ends);
            let before = develop.recipe;
            let plane = Plane::of(Size::new(100.0, 100.0));
            develop.update(DevelopAction::Carry(plane, Vec2::splat(50.0)));
            assert_eq!(develop.recipe, before, "{ends:?}");
        }
    }
}
