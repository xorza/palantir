//! [`Part`]: a piece of a sample, under the name of the feature it is made with.

use palantir::{
    Align, Border, Button, ButtonTheme, Chrome, Configure, Corners, Panel, RgbaF32, SizeSpec,
    StatefulLook, TextStyleOverrides, Ui, WidgetId, WidgetLook,
};

use crate::app_state::AppState;
use crate::catalog;
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;

/// How far a label stands over the top edge of its part, so it hides less of what it names.
pub(crate) const RISE: f32 = 12.0;
/// How far one stands over a part too small to lie on: its own height and a little.
const CLEAR: f32 = 28.0;

/// A piece of a sample made with the feature of `page`. While the parts show, a label on its top
/// edge names that feature, and a click opens it; the label takes no room, so nothing moves.
#[derive(Debug)]
#[must_use]
pub(crate) struct Part {
    page: Page,
    size: SizeSpec,
    rise: f32,
}

impl Part {
    pub(crate) fn of(page: Page, size: impl Into<SizeSpec>) -> Self {
        Self {
            page,
            size: size.into(),
            rise: RISE,
        }
    }

    /// Its label clear of the part, for one no larger than a label.
    pub(crate) const fn small(mut self) -> Self {
        self.rise = CLEAR;
        self
    }

    pub(crate) fn show(self, ui: &mut Ui, app: &mut AppState, k: Kit, body: impl FnOnce(&mut Ui)) {
        Panel::zstack()
            .id_salt(self.page)
            .size(self.size)
            .show(ui, |ui| {
                body(ui);
                if app.shows_parts && self.label(ui, k) {
                    app.goto(self.page);
                }
            });
    }

    fn label(&self, ui: &mut Ui, k: Kit) -> bool {
        let theme = label_theme(k, &ui.theme().button);
        Button::new()
            .id(label_id(self.page))
            .label(catalog::entry(self.page).label)
            .style(&theme)
            .align(Align::TOP_RIGHT)
            // Taken out of its own width, so the label never widens a part that hugs.
            .margin((-LABEL_W_MAX, -self.rise, 0.0, 0.0))
            .show(ui)
            .clicked()
    }
}

/// More than the widest label.
const LABEL_W_MAX: f32 = 200.0;

pub(crate) fn label_id(page: Page) -> WidgetId {
    WidgetId::from_hash(("showcase::part", page))
}

/// A pill on the ground, edged in the accent, the one mark a sample's own look does not hold.
fn label_theme(k: Kit, base: &ButtonTheme) -> ButtonTheme {
    let look = |fill: RgbaF32| WidgetLook {
        chrome: Chrome::rounded(fill, Corners::all(RISE))
            .with_border(Border::new(k.t.accent, M.stroke.hairline)),
        text: TextStyleOverrides::NONE
            .with_color(k.t.ink)
            .with_font_size(M.text.caption),
    };
    ButtonTheme {
        unselected: StatefulLook {
            normal: look(k.t.ground),
            hovered: look(k.t.raised),
            active: look(k.t.picked),
            disabled: base.unselected.disabled.clone(),
        },
        ..base.clone()
    }
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness};

    use crate::catalog;
    use crate::entry::PageKind;
    use crate::page::Page;
    use crate::samples::part;
    use crate::shell::Shell;

    /// A sample names the features that say they are seen in it, and no others; without its parts
    /// showing it names none.
    #[test]
    fn a_sample_s_parts_are_the_features_seen_in_it() {
        for sample in Page::ALL {
            if !matches!(catalog::entry(sample).kind, PageKind::Sample) {
                continue;
            }
            let mut h = Harness::builder(UVec2::new(1440, 900)).mono().build();
            let mut shell = Shell::open(sample);
            h.session(&mut shell).settle().unwrap();
            let named = |h: &Harness| -> Vec<Page> {
                Page::ALL
                    .into_iter()
                    .filter(|&page| h.layout_rect(part::label_id(page)).is_some())
                    .collect()
            };
            assert_eq!(named(&h), [], "{sample:?}");
            h.click("Show parts");
            h.session(&mut shell).settle().unwrap();
            let seen: Vec<Page> = Page::ALL
                .into_iter()
                .filter(|&page| match catalog::entry(page).kind {
                    PageKind::Feature(feature) => feature.seen_in.contains(&sample),
                    PageKind::Home | PageKind::Sample | PageKind::Checks => false,
                })
                .collect();
            assert!(!seen.is_empty(), "{sample:?}");
            assert_eq!(named(&h), seen, "{sample:?}");
        }
    }
}
