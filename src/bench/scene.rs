//! The screen the frame-level cases run over, and what they add around it.
//!
//! palantir's benches take the screen as a parameter: the one they run is the
//! showcase's Settings sample, in a crate that depends on this one, as a real application does.

use crate::display::system_scale::SystemScale;
use crate::fmt;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::scene::plane::Plane;
use crate::ui::Ui;
use crate::ui::app::App;
use crate::ui::assets::Assets;
use crate::ui::commands::Commands;
use crate::ui::frame::Frame;
use crate::ui::window::Window;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use crate::widgets::text::Text;
use glam::{UVec2, Vec2};
use std::fmt::Debug;
use std::vec;

/// Device pixel ratio of the bench surface.
pub const BENCH_DPR: SystemScale = SystemScale::new(2.0).unwrap();

/// One 1440p display, a 1280 × 720 window at [`BENCH_DPR`].
pub const BENCH_SURFACE: UVec2 = UVec2::new(2560, 1440);

/// Where the counter sits: inside the [`BENCH_SURFACE`] window, near its far corner.
const COUNTER_POS: Vec2 = Vec2::new(1140.0, 696.0);

/// A screen the frame-level cases record. It holds still when no input reaches it, as a cached
/// frame must paint nothing, so nothing on it animates at rest.
pub trait Scene: Debug {
    /// What a person does on it, as [`App::Action`].
    type Action: 'static;

    /// The screen at its start, which loads what it shows through `assets`.
    fn open(assets: Assets) -> Self;

    /// Take what the input of the frame asked, as [`App::update`].
    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, Self::Action>,
        commands: &mut Commands<Self::Action>,
    );

    /// Record the screen into `ui`, which it fills.
    fn record(&mut self, ui: &mut Ui<Self::Action>);

    /// Two widgets on screen the `hovering` case moves the pointer between and the damage sweep
    /// clicks. A click on one opens nothing over [`Self::field`], which the sweep clicks after.
    fn hover_targets(&self) -> [WidgetId; 2];

    /// A text field on screen, empty at the start, the `typing` case types into.
    fn field(&self) -> WidgetId;
}

/// One frame of `S`, and the two changes a case makes around it, so a screen needs no code for a
/// bench: a counter in the corner, which damages one small rect, and a transform over the whole
/// screen, which moves every paint and no layout.
#[derive(Debug)]
pub(crate) struct SceneFrame<S> {
    pub(crate) scene: S,
    pub(crate) tick: u32,
    pub(crate) scroll: Vec2,
    /// The bytes of text [`Scene::field`] recorded at the last [`Self::record`], read off the
    /// recorded shapes, so a case sees its key land whatever the screen keeps its text in.
    pub(crate) field_len: usize,
}

impl<S: Scene> SceneFrame<S> {
    pub(crate) fn open(assets: Assets) -> Self {
        Self {
            scene: S::open(assets),
            tick: 0,
            scroll: Vec2::ZERO,
            field_len: 0,
        }
    }

    pub(crate) fn record(&mut self, ui: &mut Ui<S::Action>) {
        Panel::zstack()
            .id_salt("bench-frame")
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Panel::zstack()
                    .id_salt("bench-scene")
                    .size(SizeSpec::FILL)
                    .transform(TranslateScale::from_translation(self.scroll))
                    .show(ui, |ui| self.scene.record(ui));
                Panel::canvas()
                    .id_salt("bench-counter")
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| {
                        // Fixed width, so a digit that changes moves nothing else.
                        Text::new(fmt!(ui, "Frame {:08}", self.tick))
                            .id_salt("bench-counter-text")
                            .at(COUNTER_POS)
                            .size((Sizing::fixed(120.0), Sizing::HUG))
                            .show(ui);
                    });
            });
        self.field_len = ui.forest().text_len_of(Plane::MAIN, self.scene.field());
    }

    /// The screen as an app whose record is `record`, which draws around or over it.
    pub(crate) const fn drawn<F: FnMut(&mut Self, &mut Ui<S::Action>)>(
        &mut self,
        record: F,
    ) -> Drawn<'_, S, F> {
        Drawn {
            frame: self,
            record,
        }
    }
}

impl<S: Scene> App for SceneFrame<S> {
    type Action = S::Action;

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, S::Action>,
        commands: &mut Commands<S::Action>,
    ) {
        self.scene.update(window, actions, commands);
    }

    fn record(&mut self, frame: Frame<'_, S::Action>) {
        Self::record(self, frame.keep());
    }
}

/// A screen as an app, with nothing around it.
#[derive(Debug)]
pub(crate) struct Bare<'a, S>(pub(crate) &'a mut S);

impl<S: Scene> App for Bare<'_, S> {
    type Action = S::Action;

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, S::Action>,
        commands: &mut Commands<S::Action>,
    ) {
        self.0.update(window, actions, commands);
    }

    fn record(&mut self, frame: Frame<'_, S::Action>) {
        self.0.record(frame.keep());
    }
}

/// [`SceneFrame::drawn`]'s app.
pub(crate) struct Drawn<'a, S, F> {
    frame: &'a mut SceneFrame<S>,
    record: F,
}

impl<S: Scene, F: FnMut(&mut SceneFrame<S>, &mut Ui<S::Action>)> App for Drawn<'_, S, F> {
    type Action = S::Action;

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, S::Action>,
        commands: &mut Commands<S::Action>,
    ) {
        self.frame.scene.update(window, actions, commands);
    }

    fn record(&mut self, frame: Frame<'_, S::Action>) {
        (self.record)(self.frame, frame.keep());
    }
}
