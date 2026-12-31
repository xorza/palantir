//! The screen the frame-level cases run over, and what they add around it.
//!
//! palantir's benches take the screen as a parameter: the one they run is the
//! showcase's Controls page, in a crate that depends on this one, as a real application does.

use std::fmt::Debug;
use std::vec;

use glam::Vec2;

use palantir_core::internals::Plane;
use palantir_core::parts::UiParts;
use palantir_core::widget::Recorder;
use palantir_core::{
    App, Assets, Commands, Configure, Frame, SizeSpec, Sizing, TranslateScale, Ui, WidgetId,
    Window, fmt,
};
use palantir_widgets::{Canvas, Panel, Text};

/// Where the counter sits: inside the [`BENCH_SURFACE`](palantir_core::internals::BENCH_SURFACE)
/// window, near its far corner.
const COUNTER_POS: Vec2 = Vec2::new(1140.0, 696.0);

/// A screen the frame-level cases record. It holds still when no input reaches it, as a cached
/// frame must paint nothing, so nothing on it animates at rest.
pub trait Scene: Debug {
    /// What a person does on it, as [`App::Action`].
    type Action: 'static;

    /// How many panes of glass it shows, each of which a frame painted whole blurs anew.
    const BACKDROPS: usize;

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
    fn record(&self, ui: &mut Ui<Self::Action>);

    /// Two widgets on screen the `hovering` case moves the pointer between and the damage sweep
    /// clicks. Each changes its look on the first frame of a hover, as a switch, which springs, does
    /// not. A click on one opens nothing over [`Self::field`], which the sweep clicks after.
    fn hover_targets(&self) -> [WidgetId; 2];

    /// A text field on screen, empty and with no placeholder at the start, the `typing` case types into.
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
}

impl<S: Scene> SceneFrame<S> {
    pub(crate) fn open(assets: Assets) -> Self {
        Self {
            scene: S::open(assets),
            tick: 0,
            scroll: Vec2::ZERO,
        }
    }

    pub(crate) fn record(&self, ui: &mut Ui<S::Action>) {
        Panel::zstack()
            .id_salt("bench-frame")
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Panel::zstack()
                    .id_salt("bench-scene")
                    .size(SizeSpec::FILL)
                    .transform(TranslateScale::from_translation(self.scroll))
                    .show(ui, |ui| self.scene.record(ui));
                Canvas::new()
                    .id_salt("bench-counter")
                    .size(SizeSpec::FILL)
                    .show(ui, |canvas| {
                        // Fixed width, so a digit that changes moves nothing else.
                        let counter = Text::new(fmt!(canvas.ui(), "Frame {:08}", self.tick))
                            .id_salt("bench-counter-text")
                            .size((120.0, Sizing::HUG));
                        canvas.at(COUNTER_POS, |ui| counter.show(ui));
                    });
            });
    }

    /// The bytes of text [`Scene::field`] shows in the last frame `ui` recorded, read off the
    /// recorded shapes, so a case sees its key land whatever the screen keeps its text in.
    pub(crate) fn field_len(&self, ui: &Recorder) -> usize {
        ui.forest().text_len_of(Plane::MAIN, self.scene.field())
    }

    /// The screen as an app whose record is `record`, which draws around or over it.
    pub(crate) const fn drawn<F: Fn(&Self, &mut Ui<S::Action>)>(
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

    fn record(&self, frame: Frame<'_, S::Action>) {
        Self::record(self, UiParts::of_frame(frame));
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

    fn record(&self, frame: Frame<'_, S::Action>) {
        self.0.record(UiParts::of_frame(frame));
    }
}

/// [`SceneFrame::drawn`]'s app.
pub(crate) struct Drawn<'a, S, F> {
    frame: &'a mut SceneFrame<S>,
    record: F,
}

impl<S: Scene, F: Fn(&SceneFrame<S>, &mut Ui<S::Action>)> App for Drawn<'_, S, F> {
    type Action = S::Action;

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, S::Action>,
        commands: &mut Commands<S::Action>,
    ) {
        self.frame.scene.update(window, actions, commands);
    }

    fn record(&self, frame: Frame<'_, S::Action>) {
        (self.record)(self.frame, UiParts::of_frame(frame));
    }
}
