//! Colors reach the screen as the bytes they were written as.
//!
//! CPU hex-to-linear decode and the GPU's sRGB encode must be exact inverses, and every lane between must hold display precision. A cubic fit once read `#1a1a1a` back as `#171717`; only a readback showed it. The ramp sits in the dark range, where one display step is smallest in linear light.

#![expect(
    clippy::cast_sign_loss,
    reason = "test fixtures cast non-negative sizes, coordinates, indices and color channels"
)]

use palantir::glam::{UVec2, Vec2};
use palantir::internals::Ui;
use palantir::{
    Block, Chrome, Configure, Fit, FontFamily, IconPaint, Mesh, Panel, RgbaF32, Shape, SrgbaU8,
    Stroke, Text,
};

use crate::fixtures;
use crate::fixtures::icon;
use crate::visual_rig::VisualRig;

const RAMP: [u8; 7] = [5, 8, 10, 16, 26, 32, 48];
const COL: f32 = 20.0;
const BLOCK_Y: f32 = 0.0;
const TEXT_Y: f32 = 12.0;
const LINE_Y: f32 = 44.0;
const ICON_Y: f32 = 52.0;
const MESH_Y: f32 = 64.0;
const SURFACE: UVec2 = UVec2::new(COL as u32 * RAMP.len() as u32, 76);

fn gray(v: u8) -> RgbaF32 {
    RgbaF32::hex(u32::from(v) * 0x01_01_01)
}

fn ramp(ui: &mut Ui) {
    let icons = ui.assets().load_icons(icon::atlas());
    let solid = icons.by_name("solid").expect("fixture icon");
    fixtures::canvas(ui, |canvas| {
        for (i, v) in RAMP.into_iter().enumerate() {
            let x = i as f32 * COL;
            canvas.at(Vec2::new(x, BLOCK_Y), |ui| {
                Block::new()
                    .id_salt(("block", v))
                    .size((COL, 10.0))
                    .chrome(Chrome::new(gray(v)))
                    .show(ui)
            });
            canvas.at(Vec2::new(x + 4.0, TEXT_Y), |ui| {
                Text::new("\u{2588}")
                    .id_salt(("text", v))
                    .family(FontFamily::MONO)
                    .font_size(16.0)
                    .color(gray(v))
                    .show(ui)
            });
            let ui = canvas.ui();
            ui.add_shape(
                Shape::line(Vec2::new(x + 2.0, LINE_Y), Vec2::new(x + COL - 2.0, LINE_Y)),
                Stroke::new(gray(v), 6.0),
            );
            let (left, right) = (x + 2.0, x + COL - 2.0);
            let quad = [
                Vec2::new(left, MESH_Y),
                Vec2::new(right, MESH_Y),
                Vec2::new(right, MESH_Y + 10.0),
                Vec2::new(left, MESH_Y + 10.0),
            ];
            ui.add_shape(
                Shape::mesh(&Mesh::filled_polygon(&quad, gray(v))),
                RgbaF32::WHITE,
            );
            canvas.at(Vec2::new(x + 5.0, ICON_Y), |ui| {
                Panel::zstack()
                    .id_salt(("icon", v))
                    .size(10.0)
                    .show(ui, |ui| {
                        ui.add_shape(
                            Shape::rect(),
                            IconPaint::new(solid).fit(Fit::Fill).tint(gray(v)),
                        );
                    })
            });
        }
    });
}

#[test]
fn a_dark_ramp_reads_back_as_authored() {
    let image = VisualRig::new(SURFACE)
        .clear(RgbaF32::BLACK)
        .frame(ramp)
        .image;
    for (i, v) in RAMP.into_iter().enumerate() {
        let x = i as u32 * COL as u32;
        let want = SrgbaU8::rgb(v, v, v);
        let at = |dx: u32, y: f32| image.texel(UVec2::new(x + dx, y as u32 + 5));
        assert_eq!(
            at(10, BLOCK_Y),
            want,
            "a block filled with #{v:02x}{v:02x}{v:02x}"
        );
        assert_eq!(
            at(10, LINE_Y - 5.0),
            want,
            "a line stroked with #{v:02x}{v:02x}{v:02x}"
        );
        assert_eq!(
            at(10, ICON_Y),
            want,
            "an icon tinted #{v:02x}{v:02x}{v:02x}"
        );
        assert_eq!(
            at(10, MESH_Y),
            want,
            "a mesh colored #{v:02x}{v:02x}{v:02x}"
        );
        let brightest = (x..x + COL as u32)
            .flat_map(|px| (TEXT_Y as u32..LINE_Y as u32 - 4).map(move |py| (px, py)))
            .map(|(px, py)| image.texel(UVec2::new(px, py)))
            .max_by_key(|p| p.r)
            .unwrap();
        assert_eq!(brightest, want, "a glyph colored #{v:02x}{v:02x}{v:02x}");
    }
}
