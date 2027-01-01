//! Which chrome a popup body paints.

use crate::tests_kit::face::Face;
use crate::tests_kit::harness_kit::{self, HarnessKit as _};
use crate::widgets::block::Block;
use crate::widgets::popup::Popup;
use crate::widgets::popup::popup_theme::PopupTheme;
use crate::widgets::popup::tests::support::{ANCHOR, SURFACE};
use glam::Vec2;
use palantir_core::{
    Anchor, Border, Chrome, ClipMode, Configure, Material, RgbaF32, Size, Spacing, WidgetId,
};
use palantir_host::Harness;
use palantir_render::DrawnPaint;

type Step = for<'a> fn(Popup<'a>, &'a PopupTheme) -> Popup<'a>;

/// The theme's popup slot is a popup's last resort: its panel paints and its padding insets the
/// body when the caller set neither, a `style` beats it, `Chrome::NONE` paints nothing, and the
/// in-tree containers' `panel_chrome` never reaches a popup.
#[test]
fn the_theme_popup_slot_is_the_last_resort() {
    let theme_fill = RgbaF32::hex(0x1a334d);
    let theme_padding = Spacing::all(7.0);
    let id = WidgetId::from_hash("chrome-popup");
    let style_fill = RgbaF32::hex(0x33b366);
    let style = PopupTheme {
        panel: Chrome::new(style_fill),
        material: None,
        padding: Spacing::all(5.0),
    };
    let cases: [(&str, Step, Option<RgbaF32>, Spacing); 4] = [
        ("neither", |p, _| p, Some(theme_fill), theme_padding),
        ("none", |p, _| p.chrome(Chrome::NONE), None, theme_padding),
        (
            "own padding",
            |p, _| p.padding(2.0),
            Some(theme_fill),
            Spacing::all(2.0),
        ),
        (
            "style",
            |p, s| p.style(s),
            Some(style_fill),
            Spacing::all(5.0),
        ),
    ];
    for (label, build, want, padding) in cases {
        let mut theme = harness_kit::theme();
        theme.widgets.popup.panel = Chrome::new(theme_fill);
        theme.widgets.popup.material = None;
        theme.widgets.popup.padding = theme_padding;
        theme.widgets.panel_chrome = Some(Chrome::new(RgbaF32::srgb(0.0, 1.0, 0.0)));
        let mut h: Harness = harness_kit::themed(SURFACE, theme);
        h.frame(|ui| {
            let popup = Popup::new().anchor(Anchor::at_point(ANCHOR)).id(id);
            build(popup, &style).show(ui, |ui| {
                Block::new().id(id.with("body")).size(10.0).show(ui);
            });
        });
        let [popup, body] = [id, id.with("body")].map(|id| h.layout_rect(id).unwrap());
        let [left, top, ..] = padding.to_array();
        let sums = padding.sums();
        let padded = Size::new(body.size.w + sums.w, body.size.h + sums.h);
        assert_eq!(body.min - popup.min, Vec2::new(left, top), "{label}");
        assert_eq!(popup.size, padded, "{label}");
        let fill = h.face(id).map(|face| face.fill);
        assert_eq!(fill, want.map(RgbaF32::to_srgba8), "{label}");
    }
}

/// A slot with a material draws its panel over the material, in a frame around the popup that fills
/// the popup's rect; the popup keeps its id and holds the body, padded by the slot's padding and the
/// border (5 + 2 = 7), rows stacked at the gap of 3. Layout matches a slot without a material, whose
/// panel the popup itself draws, in no frame; so does a caller's chrome over a slot with a material,
/// which wears none.
#[test]
fn a_material_draws_under_the_panel_in_a_frame_around_the_popup() {
    let id = WidgetId::from_hash("material-popup");
    let body_id = WidgetId::from_hash("material-popup-body");
    let next_id = WidgetId::from_hash("material-popup-next");
    let fill = RgbaF32::hex(0x1a334d).with_alpha(0.5);
    let panel = Chrome::rounded(fill, 6.0).with_border(Border::new(RgbaF32::WHITE, 2.0));
    let layout = |material: Option<Material>, own: Option<&Chrome>| {
        let wears = material.is_some() && own.is_none();
        let mut theme = harness_kit::theme();
        theme.widgets.panel_clip = ClipMode::Rounded;
        let mut h: Harness = harness_kit::themed(SURFACE, theme);
        let style = PopupTheme {
            panel: panel.clone(),
            material,
            padding: Spacing::all(5.0),
        };
        h.frame(|ui| {
            let popup = Popup::new()
                .anchor(Anchor::at_point(ANCHOR))
                .id(id)
                .style(&style)
                .gap(3.0);
            match own {
                Some(chrome) => popup.chrome(chrome.clone()),
                None => popup,
            }
            .show(ui, |ui| {
                for id in [body_id, next_id] {
                    Block::new().id(id).size((20.0, 10.0)).show(ui);
                }
            });
        });
        let rect = |id| h.layout_rect(id).expect("recorded");
        // A panel over a material paints in a frame around the popup.
        let (by, bare) = if wears {
            (id.with("frame"), id)
        } else {
            (id, id.with("frame"))
        };
        let [drawn] = &*h.drawn_by(by) else {
            panic!("the panel alone");
        };
        assert_eq!(drawn.rect, rect(id), "the popup fills its frame");
        let face = Face::new(panel.corners, fill, panel.paint.border);
        assert_eq!(Face::read(drawn), Some(face));
        let DrawnPaint::Box { has_material, .. } = drawn.paint else {
            panic!("a box, not {drawn:?}");
        };
        assert_eq!(has_material, wears);
        assert_eq!(h.drawn_by(bare), [], "one panel");
        [rect(id), rect(body_id), rect(next_id)]
    };
    let frost = || Some(Material::frosted(4.0));
    let worn = layout(frost(), None);
    assert_eq!(worn, layout(None, None));
    assert_eq!(worn, layout(frost(), Some(&panel)));
    assert_eq!(worn[1].min, worn[0].min + Vec2::splat(7.0));
    assert_eq!(worn[2].min, worn[1].min + Vec2::new(0.0, 10.0 + 3.0));
}
