//! [`Drawn`]: what a widget painted, as a test reads it from
//! [`Harness::drawn`](https://docs.rs/palantir/latest/palantir/struct.Harness.html#method.drawn).

use glam::Vec2;
use palantir_core::{
    Border, Corners, CubicBezier, GlyphFont, LineCap, Rect, RgbaF32, Shadow, WidgetId,
};

/// One draw of a widget, in the window's logical points, as it stood at the frame's time.
///
/// A frame keeps its colors in half floats, so compare them as
/// [`RgbaF32::to_srgba8`](RgbaF32::to_srgba8) gives them: each 8-bit color comes through unchanged.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// The widget that drew it: the one asked for, or one inside it.
    pub by: WidgetId,
    /// Where it lies, before its clips and before a paint animation turns it. A stroke's holds its
    /// path, not its width, and a shadow's is the box that casts it.
    pub rect: Rect,
    /// What was drawn there.
    pub paint: DrawnPaint,
}

/// What a [`Drawn`] paints, its opacity folded in.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum DrawnPaint {
    /// A box, a widget's chrome or a shape's. The focus ring is two of them with no fill.
    #[non_exhaustive]
    Box {
        /// The radii of its corners.
        corners: Corners,
        /// What fills it.
        fill: DrawnFill,
        /// The border inside its edge, of no width where it has none.
        border: Border,
        /// Whether it shows a material through its fill.
        has_material: bool,
    },
    /// A triangle; the draw's rect covers it.
    #[non_exhaustive]
    Triangle {
        /// What fills it.
        fill: DrawnFill,
        /// The border inside its edge, of no width where it has none.
        border: Border,
        /// Whether it shows a material through its fill.
        has_material: bool,
    },
    /// A run of text.
    #[non_exhaustive]
    Text {
        /// The whole run, also where the widget cuts it short.
        text: String,
        /// The face, its two lengths to 1/64 point.
        font: GlyphFont,
        /// The color of its glyphs.
        color: RgbaF32,
    },
    /// A line, a curve, an arc or a polyline.
    #[non_exhaustive]
    Stroke {
        /// What it follows.
        path: DrawnPath,
        /// Its width.
        width: f32,
        /// How its ends are drawn.
        cap: LineCap,
        /// Its color, which a ramp or a polyline's own colors multiply.
        color: RgbaF32,
    },
    /// A drop shadow or an inset one, its lengths to a half float.
    #[non_exhaustive]
    Shadow {
        /// The shadow cast.
        shadow: Shadow,
    },
    /// An image, or a [`GpuView`](https://docs.rs/palantir/latest/palantir/struct.GpuView.html).
    #[non_exhaustive]
    Image {
        /// The color its texels are multiplied by.
        tint: RgbaF32,
    },
    /// An icon.
    #[non_exhaustive]
    Icon {
        /// The color of a tintable icon; a colored one takes its alpha alone.
        tint: RgbaF32,
    },
    /// An effect of the app's.
    #[non_exhaustive]
    Effect {
        /// How far its paint animation is, in seconds; 0 with none.
        time_s: f32,
    },
    /// A mesh.
    #[non_exhaustive]
    Mesh,
}

/// What fills a [`DrawnPaint::Box`] or a [`DrawnPaint::Triangle`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrawnFill {
    /// One color, transparent for no fill.
    Solid(RgbaF32),
    /// A gradient, told only as one: a frame keeps it baked, not by its stops.
    Gradient,
}

/// What a [`DrawnPaint::Stroke`] follows.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawnPath {
    /// A curve, or a straight line as one.
    Cubic(CubicBezier),
    /// Part of a circle, or all of it. Angles are in radians from +x, clockwise.
    Arc {
        /// The circle's center.
        center: Vec2,
        /// The circle's radius.
        radius: f32,
        /// Where the arc starts.
        start: f32,
        /// How far it runs from there, counter-clockwise where negative.
        sweep: f32,
    },
    /// Straight lines from each point to the next.
    Points(Vec<Vec2>),
}
