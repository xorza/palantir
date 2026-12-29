//! The tour's first page as the scene palantir's frame-level benches run.

use std::vec;

use palantir::{App, Assets, Commands, WidgetId, Window};
use palantir_tests::bench::scene::Scene;

use crate::action::{Action, Ui};
use crate::pages::controls;
use crate::shell::{MAIN_WINDOW, Shell};

/// The Controls page, the rail beside it, as a person opens the tour.
#[derive(Debug)]
pub struct Showcase {
    shell: Shell,
}

impl Scene for Showcase {
    type Action = Action;

    fn open(assets: Assets) -> Self {
        let page = Shell::page_idx("Controls").expect("the tour has a Controls page");
        Self {
            shell: Shell::open(page, assets),
        }
    }

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, Action>,
        commands: &mut Commands<Action>,
    ) {
        self.shell.update(window, actions, commands);
    }

    fn record(&self, ui: &mut Ui) {
        self.shell.show(MAIN_WINDOW, ui);
    }

    fn hover_targets(&self) -> [WidgetId; 2] {
        [controls::metered_id(), controls::apply_id()]
    }

    fn field(&self) -> WidgetId {
        controls::device_name_id()
    }
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::Locator;
    use palantir::internals::{BENCH_DPR, BENCH_SURFACE};
    use palantir::{Harness, Key};
    use palantir_tests::bench::scene::Scene;

    use crate::bench::Showcase;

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
        let scene = Showcase::open(h.assets());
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
