//! Filled shape primitives: triangles and meshes.
use std::f32::consts::{FRAC_PI_2, PI};

use palantir::Recording;
use palantir::glam::Vec2;
use palantir::{Border, Mesh, Paint, RgbaF32, Shape, WidgetId};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::demo_cell::DemoCell;
use crate::scaffold::kit::{Kit, Swatches};
use crate::scaffold::knob::Knob;
use crate::scaffold::section::Section;

/// What the page keeps, ahead of its records.
pub(crate) fn prepare(app: &mut AppState) {
    app.pages.open::<LiveTriangle>();
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    live(ui, k, app);
    Section::new("Triangles")
        .apis(&[api!(Shape::triangle)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "One instanced quad each: coverage, rounded corners and the border \
                 all come from the signed distance field.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("sharp fill").show(ui, k, |ui| sharp(ui, k));
                DemoCell::new("rounded 12 px").show(ui, k, |ui| rounded(ui, k));
                DemoCell::new("fill + border").show(ui, k, |ui| bordered(ui, k));
                DemoCell::new("outline only").show(ui, k, |ui| outline(ui, k));
                DemoCell::new("play glyph — radii 0 / 4 / 10").show(ui, k, |ui| radii(ui, k));
            });
        });

    Section::new("Meshes")
        .apis(&[api!(type Mesh), api!(Shape::mesh)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Raw vertices and indices, sent straight to the mesh pipeline. Each \
                 mesh is kept in a state row and built again only when the scheme changes.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("single triangle").show(ui, k, |ui| mesh_triangle(ui, k));
                DemoCell::new("star — centroid fan").show(ui, k, |ui| polygon_star(ui, k));
                DemoCell::new("per-vertex gradient").show(ui, k, |ui| gradient_quad(ui, k));
            });
        });
}

const A: Vec2 = Vec2::new(20.0, 142.0);
const B: Vec2 = Vec2::new(84.0, 24.0);
const C: Vec2 = Vec2::new(148.0, 142.0);

fn sharp(ui: &mut Ui, k: Kit) {
    ui.add_shape(Shape::triangle(A, B, C), k.swatch.teal);
}

fn rounded(ui: &mut Ui, k: Kit) {
    ui.add_shape(Shape::triangle(A, B, C).radius(12.0_f32), k.swatch.lime);
}

fn bordered(ui: &mut Ui, k: Kit) {
    ui.add_shape(
        Shape::triangle(A, B, C).radius(10.0_f32),
        Paint::from(k.swatch.violet).with_border(Border::new(RgbaF32::WHITE, 3.0)),
    );
}

fn outline(ui: &mut Ui, k: Kit) {
    ui.add_shape(
        Shape::triangle(A, B, C).radius(8.0_f32),
        Border::new(k.swatch.orange, 3.0),
    );
}

fn radii(ui: &mut Ui, k: Kit) {
    for (i, r) in [0.0_f32, 4.0, 10.0].iter().enumerate() {
        let dy = i as f32 * 46.0;
        ui.add_shape(
            Shape::triangle(
                Vec2::new(62.0, 16.0 + dy),
                Vec2::new(62.0, 54.0 + dy),
                Vec2::new(98.0, 35.0 + dy),
            )
            .radius(*r),
            k.swatch.orange,
        );
    }
}

/// A mesh and the swatches its vertices hold.
#[derive(Debug)]
struct HeldMesh {
    of: Swatches,
    mesh: Mesh,
}

/// Builds a cell's geometry into a retained row, again only when `k`'s swatches change: a fresh
/// `Mesh` per frame allocates and re-hashes, even at three vertices.
fn retained_mesh(ui: &mut Ui, k: Kit, key: &'static str, build: impl FnOnce(&mut Mesh)) {
    let id = WidgetId::from_hash(("showcase::shapes::mesh", key));
    ui.with_state::<Option<HeldMesh>, _>(id, |ui, held| {
        held.take_if(|held| held.of != k.swatch);
        let held = held.get_or_insert_with(|| {
            let mut mesh = Mesh::new();
            build(&mut mesh);
            HeldMesh { of: k.swatch, mesh }
        });
        ui.add_shape(Shape::mesh(&held.mesh), RgbaF32::WHITE);
    });
}

fn mesh_triangle(ui: &mut Ui, k: Kit) {
    retained_mesh(ui, k, "triangle", |m| {
        let a = m.add_vertex(B, k.swatch.red);
        let b = m.add_vertex(C, k.swatch.red);
        let c = m.add_vertex(A, k.swatch.red);
        m.add_triangle(a, b, c);
    });
}

/// 5-pointed star fanned around the centroid, since it is concave.
fn polygon_star(ui: &mut Ui, k: Kit) {
    retained_mesh(ui, k, "star", |m| {
        let (cx, cy) = (84.0_f32, 84.0_f32);
        let (r_outer, r_inner) = (72.0_f32, 29.0_f32);
        let point = |i: usize| {
            let theta = -FRAC_PI_2 + i as f32 * PI / 5.0;
            let r = if i.is_multiple_of(2) {
                r_outer
            } else {
                r_inner
            };
            Vec2::new(cx + r * theta.cos(), cy + r * theta.sin())
        };
        let centroid = m.add_vertex(Vec2::new(cx, cy), k.swatch.orange);
        let first = m.add_vertex(point(0), k.swatch.orange);
        let mut prev = first;
        for i in 1..10 {
            let next = m.add_vertex(point(i), k.swatch.orange);
            m.add_triangle(centroid, prev, next);
            prev = next;
        }
        m.add_triangle(centroid, prev, first);
    });
}

fn gradient_quad(ui: &mut Ui, k: Kit) {
    retained_mesh(ui, k, "gradient-quad", |m| {
        let tl = m.add_vertex(Vec2::new(16.0, 16.0), k.swatch.red);
        let tr = m.add_vertex(Vec2::new(152.0, 16.0), k.swatch.lime);
        let br = m.add_vertex(Vec2::new(152.0, 152.0), k.swatch.teal);
        let bl = m.add_vertex(Vec2::new(16.0, 152.0), k.swatch.orange);
        m.add_triangle(tl, tr, br);
        m.add_triangle(tl, br, bl);
    });
}

#[derive(Debug)]
struct LiveTriangle {
    radius: f32,
    border: f32,
}

impl Default for LiveTriangle {
    fn default() -> Self {
        Self {
            radius: 12.0,
            border: 3.0,
        }
    }
}

fn live(ui: &mut Ui, k: Kit, app: &AppState) {
    Section::new("Live triangle")
        .apis(&[api!(Shape::triangle)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Round the corners and widen the border: the same instanced quad draws every \
                 value, its coverage from the signed distance field.",
            );
            let l = app.pages.get::<LiveTriangle>();
            Knob {
                label: "radius",
                range: 0.0..=40.0,
                step: 1.0,
                unit: " px",
            }
            .show(ui, k, l.radius)
            .on_change(ui, |v| Action::set(|s: &mut LiveTriangle| &mut s.radius, v));
            Knob {
                label: "border",
                range: 0.0..=12.0,
                step: 0.5,
                unit: " px",
            }
            .show(ui, k, l.border)
            .on_change(ui, |v| Action::set(|s: &mut LiveTriangle| &mut s.border, v));
            let (radius, border) = (l.radius, l.border);
            DemoCell::new("the knobs' triangle").show(ui, k, |ui| {
                ui.add_shape(
                    Shape::triangle(A, B, C).radius(radius),
                    Paint::from(k.swatch.violet).with_border(Border::new(k.t.ink, border)),
                );
            });
        });
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{ColorScheme, Harness, Palette};

    use crate::pages::shapes::retained_mesh;
    use crate::scaffold::kit::Kits;

    /// A held mesh is built when it first shows and again when the scheme's swatches change, not
    /// on a frame that keeps them.
    #[test]
    fn a_held_mesh_follows_the_scheme() {
        let kits = Kits::default();
        let dark = kits.kit(ColorScheme::Dark, &Palette::DARK);
        let light = kits.kit(ColorScheme::Light, &Palette::LIGHT);
        let mut h = Harness::builder(UVec2::new(200, 200)).actions().build();
        let mut builds = 0;
        for (k, want) in [(dark, 1), (light, 2), (light, 2), (dark, 3)] {
            h.frame(|ui| retained_mesh(ui, k, "test", |_| builds += 1));
            assert_eq!(builds, want);
        }
    }
}
