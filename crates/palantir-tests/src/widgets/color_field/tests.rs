//! What a change of a field's hue repaints.

use glam::UVec2;
use palantir_core::parts::{Damage, RenderPlan};
use palantir_core::{ColorCoords, Configure, WidgetId};
use palantir_host::Harness;
use palantir_widgets::ColorField;

#[test]
fn a_hue_change_repaints_the_whole_field() {
    let id = WidgetId::from_hash("field-repaint");
    let mut h = Harness::mono(UVec2::new(800, 600));
    let state = ColorCoords::default()
        .with_hue(0.3)
        .with_saturation(0.5)
        .with_value(0.5);
    h.prime(2, |ui| {
        ColorField::new(state).id(id).show(ui);
    });
    let report = h.frame_recorded(|ui| {
        ColorField::new(state.with_hue(0.9)).id(id).show(ui);
    });
    let field = h.rect(id).expect("the field was laid out");
    let Some(RenderPlan {
        damage: Damage::Partial(damage),
        ..
    }) = report.plan
    else {
        panic!(
            "a hue change must damage part of the frame, got {:?}",
            report.plan
        );
    };
    let covered = damage.region.iter_rects().any(|r| {
        r.min.x <= field.min.x
            && r.min.y <= field.min.y
            && r.max().x >= field.max().x
            && r.max().y >= field.max().y
    });
    assert!(
        covered,
        "the field {field:?} is not inside the damage {damage:?}"
    );
}
