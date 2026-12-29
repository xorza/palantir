//! A polyline lowered to its segment and joint instances, in scratch kept across frames.

use crate::renderer::frontend::composer::geometry;
use crate::renderer::render_buffer::clip_chain::ClipChain;
use crate::renderer::render_buffer::curve_caps::{CapEnds, CurveCaps};
use crate::renderer::render_buffer::curve_instance::CurveInstance;
use crate::renderer::render_buffer::curve_kind::CurveKind;
use glam::Vec2;
use palantir_core::parts::{FillKind, RgbaF16, color};
use palantir_core::{LineCap, LineJoin, RgbaF32};

/// The points of the polyline being lowered in physical px, which of them it keeps, and each kept
/// segment's direction and colors.
#[derive(Debug, Default)]
pub(super) struct PolylineScratch {
    points: Vec<Vec2>,
    kept: Vec<u32>,
    dirs: Vec<Vec2>,
    colors: Vec<SegmentColors>,
}

/// How a kept polyline paints: its recorded colors, the stroke's color they multiply, faded by a
/// paint animation, its physical width, its cap and its join.
#[derive(Clone, Copy, Debug)]
pub(super) struct PolylineLook<'a> {
    pub(super) colors: StagedColors<'a>,
    pub(super) color: RgbaF16,
    pub(super) width: f32,
    pub(super) cap: LineCap,
    pub(super) join: LineJoin,
    pub(super) clip: ClipChain,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum StagedColors<'a> {
    Single,
    PerPoint(&'a [RgbaF16]),
    PerSegment(&'a [RgbaF16]),
}

#[derive(Clone, Copy, Debug)]
struct SegmentColors {
    start: RgbaF16,
    end: RgbaF16,
}

impl StagedColors<'_> {
    /// The color the polyline starts in, `color` where it has none of its own.
    pub(super) fn first(self, color: RgbaF16) -> RgbaF16 {
        match self {
            Self::Single => color,
            Self::PerPoint(recorded) | Self::PerSegment(recorded) => tinted(recorded[0], color),
        }
    }
}

/// A recorded color as it draws: the stroke's `color`, a paint animation's fade in it, multiplies
/// it.
fn tinted(recorded: RgbaF16, color: RgbaF16) -> RgbaF16 {
    RgbaF16::of(color::tinted(recorded.into(), color.into()))
}

impl SegmentColors {
    const fn flat(color: RgbaF16) -> Self {
        Self {
            start: color,
            end: color,
        }
    }
}

impl PolylineScratch {
    /// Take `points`, in physical px, and keep only those beyond the coincidence threshold from
    /// their predecessor; dropped points take their colors with them. How many stay: two or more
    /// have a length, and one has its cap alone.
    pub(super) fn keep(&mut self, points: impl Iterator<Item = Vec2>) -> usize {
        self.points.clear();
        self.points.extend(points);
        self.kept.clear();
        let mut prev: Option<Vec2> = None;
        for (i, &q) in self.points.iter().enumerate() {
            if prev.is_none_or(|p| {
                (q - p).length_squared() > geometry::POLYLINE_COINCIDENT_EPS_SQUARED
            }) {
                self.kept.push(i as u32);
                prev = Some(q);
            }
        }
        self.kept.len()
    }

    /// Push the kept polyline's instances into `curves`, painted as `look`: one per segment, then
    /// one per joint that turns.
    pub(super) fn emit(&mut self, look: PolylineLook<'_>, curves: &mut Vec<CurveInstance>) {
        let PolylineLook {
            colors: src_colors,
            color,
            width,
            cap,
            join,
            clip,
        } = look;
        debug_assert!(self.kept.len() >= 2, "only a kept polyline emits");
        let Self {
            points,
            kept,
            dirs,
            colors,
        } = self;
        dirs.clear();
        dirs.extend(
            kept.windows(2)
                .map(|pair| (points[pair[1] as usize] - points[pair[0] as usize]).normalize()),
        );
        // Each segment's colors, `k -> k+1` indexed through `kept`, worked out once: a segment's
        // and both its joints' read them.
        let tinted = |recorded| tinted(recorded, color);
        colors.clear();
        let pairs = kept.windows(2);
        match src_colors {
            StagedColors::Single => colors.extend(pairs.map(|_| SegmentColors::flat(color))),
            StagedColors::PerPoint(recorded) => colors.extend(pairs.map(|pair| SegmentColors {
                start: tinted(recorded[pair[0] as usize]),
                end: tinted(recorded[pair[1] as usize]),
            })),
            StagedColors::PerSegment(recorded) => colors.extend(
                pairs.map(|pair| SegmentColors::flat(tinted(recorded[pair[1] as usize - 1]))),
            ),
        }
        let points = points.as_slice();
        let kept = kept.as_slice();
        let dirs = dirs.as_slice();
        let colors = colors.as_slice();
        let point = |k: usize| points[kept[k] as usize];
        let segment_count = dirs.len();
        curves.reserve(2 * segment_count - 1);
        for k in 0..segment_count {
            // The directions of the segments it joins, unread at a stroke's end.
            let before = if k > 0 { dirs[k - 1] } else { Vec2::ZERO };
            let after = dirs.get(k + 1).copied().unwrap_or(Vec2::ZERO);
            let segment = colors[k];
            curves.push(CurveInstance {
                p0: point(k),
                p1: before,
                p2: after,
                p3: point(k + 1),
                t0: dirs[k].x,
                t1: dirs[k].y,
                width,
                color0: segment.start,
                color1: segment.end,
                caps: CurveCaps::new(cap, CapEnds::of_segment(k, segment_count)),
                kind: CurveKind::SEGMENT,
                fill_kind: FillKind::SOLID,
                clip,
                ..bytemuck::Zeroable::zeroed()
            });
        }
        // One join instance per joint that turns fills the wedge between its segments' end faces,
        // in the premultiplied linear average of the adjacent colors. Between equal directions there
        // is no wedge.
        for k in 1..segment_count {
            let d_a = dirs[k - 1];
            let d_b = dirs[k];
            if d_a == d_b {
                continue;
            }
            let ca = colors[k - 1].end;
            let cb = colors[k].start;
            let color = if ca == cb {
                ca
            } else {
                RgbaF16::of(premultiplied_midpoint(ca.into(), cb.into()))
            };
            curves.push(CurveInstance {
                p0: point(k),
                p1: d_a,
                p2: d_b,
                width,
                color0: color,
                color1: color,
                kind: geometry::polyline_join_kind(d_a, d_b, join),
                fill_kind: FillKind::SOLID,
                clip,
                ..bytemuck::Zeroable::zeroed()
            });
        }
    }
}

/// The straight color halfway between `a` and `b`, interpolated premultiplied. A midpoint with no
/// alpha is transparent black.
fn premultiplied_midpoint(a: RgbaF32, b: RgbaF32) -> RgbaF32 {
    let (a, b) = (color::premultiplied(a), color::premultiplied(b));
    let alpha = f32::midpoint(a.a, b.a);
    if alpha <= 0.0 {
        return RgbaF32::TRANSPARENT;
    }
    let channel = |x: f32, y: f32| f32::midpoint(x, y) / alpha;
    RgbaF32 {
        r: channel(a.r, b.r),
        g: channel(a.g, b.g),
        b: channel(a.b, b.b),
        a: alpha,
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::renderer::frontend::composer::polyline_scratch::PolylineScratch;

    use palantir_core::suite_internals::heap;

    impl PolylineScratch {
        pub(crate) const fn scratch_bytes(&self) -> usize {
            let Self {
                points,
                kept,
                dirs,
                colors,
            } = self;
            heap::vec_bytes(points)
                + heap::vec_bytes(kept)
                + heap::vec_bytes(dirs)
                + heap::vec_bytes(colors)
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::renderer::frontend::composer::polyline_scratch::PolylineScratch;
    use glam::Vec2;

    impl PolylineScratch {
        pub(crate) fn dirs(&self) -> &[Vec2] {
            &self.dirs
        }
    }
}
