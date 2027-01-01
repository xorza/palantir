//! The clip a popup leaves in the tree, which its public draws leave out.

use glam::{UVec2, Vec2};
use palantir_core::{
    Anchor, Chrome, ClipMode, ColorScheme, Configure, Corners, Layer, Material, RgbaF32, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{Popup, PopupTheme, Theme, WidgetsTheme};

/// A popup over a material clips its body to its panel's corners, though the panel paints in a frame
/// around it, as one that paints its panel itself.
#[test]
fn a_popup_clips_to_its_panels_corners_over_a_material_too() {
    let id = WidgetId::from_hash("popup");
    for material in [None, Some(Material::frosted(4.0))] {
        let wears = material.is_some();
        let style = PopupTheme {
            panel: Chrome::rounded(RgbaF32::srgb(0.1, 0.2, 0.3), 6.0),
            material,
            ..Theme::stock(ColorScheme::Dark).widgets.popup
        };
        let mut h = Harness::mono(UVec2::new(400, 400));
        h.ui_mut().theme_part_mut::<WidgetsTheme>().panel_clip = ClipMode::Rounded;
        h.frame(|ui| {
            let popup = Popup::new().anchor(Anchor::at_point(Vec2::splat(50.0)));
            popup.id(id).style(&style).show(ui, |_| {});
        });
        let popup = h.node_of(id).expect("recorded").node;
        assert_eq!(h.node_of(id.with("frame")).is_some(), wears);
        let tree = h.ui().tree(Layer::Popup);
        let clip = tree.cur.nodes.attrs()[popup.idx()].clip_mode();
        assert_eq!(clip, ClipMode::Rounded, "over a material: {wears}");
        assert_eq!(
            tree.chrome(popup).map(|row| row.corners),
            Some(Corners::all(6.0)),
            "over a material: {wears}"
        );
    }
}
