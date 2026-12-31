//! The Controls page as the scene palantir's frame-level benches run.

use std::vec;

use palantir::{App, Assets, Commands, WidgetId, Window};
use palantir_tests::bench::scene::Scene;

use crate::app::{Action, Showcase, Ui};
use crate::pages::{self, controls};

/// The Controls page, between the rail and the bar, as a person sees it.
#[derive(Debug)]
pub struct ControlsScene {
    app: Showcase,
}

impl Scene for ControlsScene {
    type Action = Action;

    /// The bar.
    const BACKDROPS: usize = 1;

    fn open(assets: Assets) -> Self {
        Self {
            app: Showcase::open(pages::named("Controls"), assets),
        }
    }

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, Action>,
        commands: &mut Commands<Action>,
    ) {
        self.app.update(window, actions, commands);
    }

    fn record(&self, ui: &mut Ui) {
        self.app.show(ui);
    }

    fn hover_targets(&self) -> [WidgetId; 2] {
        [controls::ask_id(), controls::never_id()]
    }

    fn field(&self) -> WidgetId {
        controls::name_id()
    }
}

#[cfg(test)]
mod tests {
    use crate::app::Action;
    use palantir::Locator;
    use palantir::internals::{BENCH_DPR, BENCH_SURFACE};
    use palantir::{Harness, Key};
    use palantir_tests::bench::scene::Scene;

    use crate::bench::ControlsScene;

    /// What the frame cases aim at answers on their surface: a pointer at the middle of a hover
    /// target hovers it, as one under the page's fold would not, a click on each leaves the field
    /// uncovered, and a key reaches it.
    /// The field's text is what its widget records, as the inspection reads it.
    #[test]
    fn the_targets_answer_on_the_bench_surface() {
        let mut h = Harness::builder(BENCH_SURFACE)
            .system_scale(BENCH_DPR)
            .actions()
            .build();
        let scene = ControlsScene::open(h.assets());
        h.frame(|ui| scene.record(ui));
        for id in scene.hover_targets() {
            let rect = h.shown().response_for(id).rect.expect("the target shows");
            h.hover(Locator::point(rect.center()));
            h.frame(|ui| scene.record(ui));
            assert!(h.shown().response_for(id).is_hovered(), "{id:?}");
            h.click(id);
            h.frame(|ui| scene.record(ui));
        }
        let field = scene.field();
        h.click(field);
        h.frame(|ui| scene.record(ui));
        assert_eq!(h.window().focused(), Some(field), "the click focuses it");
        let field_text = |h: &Harness<Action>| {
            let mut widgets = Vec::new();
            h.shown().inspect(&mut widgets);
            widgets
                .into_iter()
                .find(|widget| widget.id == field)
                .expect("the field shows")
                .text
        };
        assert_eq!(field_text(&h), "", "the field starts empty");
        h.key(Key::Char('x'));
        h.frame(|ui| scene.record(ui));
        assert_eq!(field_text(&h), "x", "the key lands");
    }
}
