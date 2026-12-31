//! Shapes: rectangles, circles and triangles, and a mesh of your own points.

use std::f32::consts::{FRAC_PI_2, PI};

use palantir::glam::Vec2;
use palantir::{Border, Corners, Mesh, Paint, RgbaF32, Shape};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, figure, knob};
use crate::style::{self, BLUE, GREEN, ORANGE, RED, VIOLET};

const SOURCE: Source = Source {
    file: "pages/shapes.rs",
    text: include_str!("shapes.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    radius: f32,
    border: f32,
    /// Built once, as a mesh made anew in each frame would be sent to the GPU in each.
    star: Mesh,
    square: Mesh,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Radius(f32),
    Border(f32),
}

impl Default for State {
    fn default() -> Self {
        Self {
            radius: 14.0,
            border: 4.0,
            star: star(),
            square: square(),
        }
    }
}

impl State {
    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Radius(radius) => self.radius = radius,
            Edit::Border(border) => self.border = border,
        }
    }
}

const TRIANGLE: Demo = Demo::new("A triangle", SOURCE, "fn triangle")
    .about("The GPU works out its edge at each pixel, so it stays smooth at any size.")
    .drawing(240.0, 200.0);
const BASIC: Demo = Demo::new("Fill and border", SOURCE, "fn basic")
    .about("A shape is drawn on the widget that is being recorded, and takes no room of its own.")
    .figures();
const MESHES: Demo = Demo::new("A mesh", SOURCE, "fn star")
    .about("Your own points, each with a color, and the triangles between them.")
    .figures();

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.shapes;
    TRIANGLE.show_with(
        ui,
        app,
        |ui| triangle(ui, state),
        |ui| {
            knob(ui, "Radius", state.radius, 0.0..=40.0, " px", |v| {
                Action::Shapes(Edit::Radius(v))
            });
            knob(ui, "Border", state.border, 0.0..=12.0, " px", |v| {
                Action::Shapes(Edit::Border(v))
            });
        },
    );
    BASIC.show(ui, app, basic);
    MESHES.show(ui, app, |ui| {
        figure(ui, "One color", (160.0, 160.0), |ui| {
            ui.add_shape(Shape::mesh(&state.star), RgbaF32::WHITE);
        });
        figure(ui, "A color at each point", (160.0, 160.0), |ui| {
            ui.add_shape(Shape::mesh(&state.square), RgbaF32::WHITE);
        });
    });
}

fn triangle(ui: &mut Ui, state: &State) {
    let ink = style::colors(ui).ink;
    let (left, top, right) = (
        Vec2::new(10.0, 190.0),
        Vec2::new(120.0, 10.0),
        Vec2::new(230.0, 190.0),
    );
    ui.add_shape(
        Shape::triangle(left, top, right).radius(state.radius),
        Paint::from(VIOLET).with_border(Border::new(ink, state.border)),
    );
}

fn basic(ui: &mut Ui) {
    let size = (120.0, 100.0);
    figure(ui, "Four corners", size, |ui| {
        let corners = Corners::new(40.0, 4.0, 24.0, 0.0);
        ui.add_shape(Shape::rect().corners(corners), BLUE);
    });
    figure(ui, "A circle", size, |ui| {
        ui.add_shape(Shape::circle(), GREEN);
    });
    figure(ui, "A border alone", size, |ui| {
        ui.add_shape(Shape::rect().corners(16.0), Border::new(ORANGE, 4.0));
    });
    figure(ui, "Both", size, |ui| {
        let both = Paint::from(VIOLET).with_border(Border::new(ORANGE, 4.0));
        ui.add_shape(Shape::rect().corners(16.0), both);
    });
}

fn star() -> Mesh {
    let point = |tip: usize| {
        let radius = if tip.is_multiple_of(2) { 78.0 } else { 32.0 };
        let angle = -FRAC_PI_2 + tip as f32 * PI / 5.0;
        Vec2::splat(80.0) + radius * Vec2::from_angle(angle)
    };
    let mut mesh = Mesh::new();
    let center = mesh.add_vertex(Vec2::splat(80.0), ORANGE);
    let first = mesh.add_vertex(point(0), ORANGE);
    let mut last = first;
    for tip in 1..10 {
        let next = mesh.add_vertex(point(tip), ORANGE);
        mesh.add_triangle(center, last, next);
        last = next;
    }
    mesh.add_triangle(center, last, first);
    mesh
}

fn square() -> Mesh {
    let mut mesh = Mesh::new();
    let top_left = mesh.add_vertex(Vec2::new(8.0, 8.0), RED);
    let top_right = mesh.add_vertex(Vec2::new(152.0, 8.0), GREEN);
    let bottom_right = mesh.add_vertex(Vec2::new(152.0, 152.0), BLUE);
    let bottom_left = mesh.add_vertex(Vec2::new(8.0, 152.0), ORANGE);
    mesh.add_triangle(top_left, top_right, bottom_right);
    mesh.add_triangle(top_left, bottom_right, bottom_left);
    mesh
}
