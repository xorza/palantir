//! Which shadow corners get a baked cutout table this frame, and where in the atlas each goes.
//!
//! From `CUTOUT_MIN_SIGMA` up, a blurred shadow is its sharp box less four corner cutouts
//! (`cutout_box_coverage` in `shadow.wgsl`), which depend only on radius `r` and blur `σ`. Each
//! distinct `(r, σ)` can get a table baked by `fs_cutout_bake` into the pool's mask pages, where
//! [`CutoutPlacements`](crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacements)
//! keeps it across frames and windows with the texels baked (`CutoutTables`).
//!
//! A key gets a table only when its corners' shown area costs more to shade
//! ([`CutoutPlan::SHADED_NODES`] per pixel) than to bake ([`CutoutPlan::BAKED_NODES`] per texel,
//! `(10 / σ)²` texels per pixel). A frame bakes only the texels its repainted pixels read
//! ([`BakeTable`]).
//!
//! A partial repaint must pick the same forms as a full one (a table and the shaded cutout differ
//! by an 8-bit level), but the encoder culls draws outside the damage. So the plan keeps a census
//! of the last frame's shadows; if a key's decision moves under a shadow not redrawn whole,
//! [`Census::Stale`] makes the frame repaint in full. The census holds what a shadow's clip lets
//! show, as the encoder culls by that: a card's shadow that reaches past its clip is not redrawn by a
//! repaint out there.
//!
//! A shadow whose shown corners all read tables draws through the cheaper `fs_shadow_tables`
//! ([`ShadowEntry`]), else `fs_shadow`.

use crate::gpu::atlas::atlas_format::AtlasFormat;
use crate::gpu::atlas::atlas_handle::Placement;
use crate::gpu::atlas::page_list::{MAX_PAGES, PageListConfig};
use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacing;
use crate::gpu::pipeline::quad_pipeline::quad_draw::ShadowEntry;
use crate::renderer::render_buffer::quad_draw_row::{QuadDrawRows, QuadKey};
use crate::renderer::render_buffer::shadow_instance::{ShadowInstance, ShadowKind};
use crate::renderer::repaint_scissors::RepaintScissors;
use bytemuck::{Pod, Zeroable};
use glam::{U16Vec2, UVec2, Vec2};
use palantir_core::parts::{AA_HALF_WIDTH, LoweredShadowGeometry, URect, corners};
use palantir_core::{Rect, Size};
use std::cmp::Reverse;
use std::mem;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct BakeTable {
    pub table: u32,
    pub r: f32,
    pub sigma: f32,
    pub lo: U16Vec2,
    pub hi: U16Vec2,
}

impl BakeTable {
    pub(crate) const fn key(self) -> CutoutKey {
        CutoutKey::new(self.r, self.sigma)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub(crate) struct CornerTables(pub(crate) [u32; 4]);

impl CornerTables {
    const NONE: Self = Self([CutoutPlan::NONE; 4]);
}

/// One shadow corner in its quad's own unturned frame: cutout radius, the region where the cutout
/// is nonzero, and the arc center with reflection signs.
#[derive(Clone, Copy, Debug)]
struct CutoutCorner {
    r: f32,
    region: Rect,
    center: Vec2,
    sign: Vec2,
}

impl CutoutCorner {
    /// Area of the region inside its `shaded` quad and the `viewport`, both in the quad's own
    /// frame; zero with no radius. Under a turn the viewport is a bound, so the area counts too
    /// much, which bakes a table or shades a corner nobody sees, and draws the same.
    fn shown_area(&self, shaded: Rect, viewport: Rect) -> f32 {
        if self.r <= 0.0 {
            return 0.0;
        }
        self.region
            .intersect(shaded)
            .and_then(|region| region.intersect(viewport))
            .map_or(0.0, Rect::area)
    }

    /// Texels of this corner's `side`-texel table at `σ` that pixels centered in `seen` read:
    /// `cutout_lookup` maps `p` to `t = (sign · (p − center) + reach) · TEXELS_PER_SIGMA / σ` and
    /// reads the texels either side, plus one per side for GPU last-bit differences.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a side is at most `MAX_SIDE`, exact in f32"
    )]
    fn texels(&self, seen: Rect, sigma: f32, side: u32) -> TexelSpan {
        let reach = LoweredShadowGeometry::REACH_SIGMAS * sigma + AA_HALF_WIDTH;
        let scale = CutoutPlan::TEXELS_PER_SIGMA / sigma;
        let a = (seen.min - self.center) * self.sign;
        let b = (seen.max() - self.center) * self.sign;
        let side = Vec2::splat(side as f32);
        let lo = ((a.min(b) + reach) * scale).floor() - 1.0;
        let hi = ((a.max(b) + reach) * scale).floor() + 3.0;
        TexelSpan {
            lo: lo.clamp(Vec2::ZERO, side).as_uvec2(),
            hi: hi.clamp(Vec2::ZERO, side).as_uvec2(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct TexelSpan {
    lo: UVec2,
    hi: UVec2,
}

impl TexelSpan {
    const EMPTY: Self = Self {
        lo: UVec2::MAX,
        hi: UVec2::ZERO,
    };

    const fn is_empty(self) -> bool {
        self.lo.x >= self.hi.x || self.lo.y >= self.hi.y
    }

    fn union(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct KeyUse {
    key: CutoutKey,
    area: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CutoutKey {
    r: u32,
    sigma: u32,
}

impl CutoutKey {
    pub const fn new(r: f32, sigma: f32) -> Self {
        Self {
            r: r.to_bits(),
            sigma: sigma.to_bits(),
        }
    }

    const fn r(self) -> f32 {
        f32::from_bits(self.r)
    }

    const fn sigma(self) -> f32 {
        f32::from_bits(self.sigma)
    }
}

#[derive(Clone, Copy, Debug)]
struct CensusShadow {
    /// The whole pixels the shadow shades, on the surface and in its clip.
    shaded: Rect,
    uses: [KeyUse; 4],
}

/// A shadow of the frame, and where on the surface its clip lets it draw.
#[derive(Clone, Copy, Debug)]
struct DrawnShadow {
    instance: ShadowInstance,
    visible: Rect,
}

/// How shadow corners get their cutout; the shaded reference exists only in builds that test it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CutoutMode {
    Bake,
    /// Shaded per pixel: the reference the visual suite holds the tables to.
    #[cfg(feature = "internals")]
    Shade,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CutoutFrame<'a> {
    pub(crate) quads: &'a QuadDrawRows,
    pub(crate) repaint: &'a RepaintScissors,
    pub(crate) viewport: UVec2,
}

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Census {
    Cur,
    /// A shadow not redrawn whole gained or lost a table: the frame repaints in full.
    Stale,
}

#[derive(Debug)]
pub(crate) struct CutoutPlan {
    mode: CutoutMode,
    census: Vec<CensusShadow>,
    next: Vec<CensusShadow>,
    keys: Vec<KeyUse>,
    codes: Vec<u32>,
    order: Vec<u32>,
    /// The keys this plan holds a placement for, sorted: its last committed frame's tables and any
    /// a stale frame placed since.
    held: Vec<CutoutKey>,
    spans: Vec<TexelSpan>,
    repaint: Vec<Rect>,
    tabled: Vec<CutoutKey>,
    last_tabled: Vec<CutoutKey>,
    tables: Vec<BakeTable>,
    corners: Vec<CornerTables>,
    entries: Vec<ShadowEntry>,
}

impl CutoutPlan {
    pub(crate) const MIN_SIGMA: f32 = 0.25;
    pub(crate) const TEXELS_PER_SIGMA: f32 = 10.0;
    pub(crate) const NONE: u32 = u32::MAX;
    /// Bits of each origin coordinate in a code; reaches a page edge of `1 << 11`.
    pub(crate) const COORD_BITS: u32 = 11;
    pub(crate) const SIDE_SHIFT: u32 = 2 * Self::COORD_BITS;
    pub(crate) const PAGE_SHIFT: u32 = Self::SIDE_SHIFT + 8;
    /// Midpoint nodes of the shaded cutout (`CUTOUT_NODES`).
    pub(crate) const SHADED_NODES: u32 = 12;
    pub(crate) const BAKED_NODES: u32 = 24;
    pub(crate) const SERIES_MIN_SIGMA: f32 = 4.0;
    const MAX_SIDE: u32 = 1 << (Self::PAGE_SHIFT - Self::SIDE_SHIFT);

    pub(crate) const fn new() -> Self {
        Self::with_mode(CutoutMode::Bake)
    }

    const fn with_mode(mode: CutoutMode) -> Self {
        Self {
            mode,
            census: Vec::new(),
            next: Vec::new(),
            keys: Vec::new(),
            codes: Vec::new(),
            order: Vec::new(),
            held: Vec::new(),
            spans: Vec::new(),
            repaint: Vec::new(),
            tabled: Vec::new(),
            last_tabled: Vec::new(),
            tables: Vec::new(),
            corners: Vec::new(),
            entries: Vec::new(),
        }
    }

    /// Plans the tables of `frame`, placed through `placing`; the census supplies shadows a
    /// partial frame doesn't redraw. On [`Census::Stale`] the outputs are void.
    pub(crate) fn build(
        &mut self,
        frame: CutoutFrame<'_>,
        placing: &mut CutoutPlacing<'_>,
    ) -> Census {
        let CutoutFrame {
            quads,
            repaint,
            viewport,
        } = frame;
        self.tables.clear();
        self.corners.clear();
        self.entries.clear();
        #[cfg(feature = "internals")]
        if matches!(self.mode, CutoutMode::Shade) {
            if quads.key().contains(&QuadKey::Shadow) {
                self.corners.resize(quads.len(), CornerTables::NONE);
                self.entries.resize(quads.len(), ShadowEntry::General);
            }
            return Census::Cur;
        }
        let viewport = Rect::from_min_max(Vec2::ZERO, viewport.as_vec2());
        let partial = match repaint {
            RepaintScissors::Full => None,
            RepaintScissors::Partial(rects) => Some(rects),
        };
        // A shadow the scissors cover whole is redrawn. They are disjoint, so the pixels it
        // touches lie under them all exactly when their parts inside it add up to it.
        let reached = |shaded: Rect| match partial {
            None => true,
            Some(rects) => rects.iter().any(|rect| shaded.intersects(Rect::from(rect))),
        };
        let covered = |shaded: Rect| match partial {
            None => true,
            Some(rects) => {
                let touched = URect::covering(shaded);
                rects
                    .iter()
                    .filter_map(|rect| rect.intersect(touched))
                    .map(URect::area)
                    .sum::<u64>()
                    == touched.area()
            }
        };
        self.next.clear();
        self.next
            .extend(self.census.iter().filter(|shadow| !reached(shadow.shaded)));
        for shadow in shadows(quads, viewport).flatten() {
            if let Some(shadow) = Self::census_shadow(&shadow)
                && reached(shadow.shaded)
            {
                self.next.push(shadow);
            }
        }
        self.decide(placing);
        if partial.is_some() {
            let last = &self.last_tabled;
            let moved = self
                .census
                .iter()
                .filter(|shadow| !covered(shadow.shaded))
                .flat_map(|shadow| shadow.uses)
                .filter(|used| used.area > 0.0)
                .any(|used| {
                    self.tabled.binary_search(&used.key).is_ok()
                        != last.binary_search(&used.key).is_ok()
                });
            if moved {
                return Census::Stale;
            }
        }
        mem::swap(&mut self.census, &mut self.next);
        mem::swap(&mut self.tabled, &mut self.last_tabled);
        self.release_untabled(placing);
        if !quads.key().contains(&QuadKey::Shadow) {
            return Census::Cur;
        }
        self.repaint.clear();
        match partial {
            None => self.repaint.push(viewport),
            Some(rects) => self.repaint.extend(rects.iter().map(Rect::from)),
        }
        self.spans.clear();
        self.spans.resize(self.keys.len(), TexelSpan::EMPTY);
        self.corners.reserve(quads.len());
        self.entries.reserve(quads.len());
        for shadow in shadows(quads, viewport) {
            let Some((DrawnShadow { instance, visible }, corners)) = shadow.and_then(|shadow| {
                Self::cutout_corners(&shadow.instance).map(|corners| (shadow, corners))
            }) else {
                self.corners.push(CornerTables::NONE);
                self.entries.push(ShadowEntry::General);
                continue;
            };
            let sigma = instance.sigma();
            let shaded = instance.header.own_shaded_rect();
            let shown = instance.header.in_own_frame(visible);
            let mut codes = CornerTables::NONE.0;
            let mut tabled = true;
            for (code, corner) in codes.iter_mut().zip(&corners) {
                let key = CutoutKey::new(corner.r, sigma);
                match self.keys.binary_search_by_key(&key, |used| used.key) {
                    Ok(at) if self.codes[at] != Self::NONE => {
                        *code = self.codes[at];
                        let side = Self::side(key);
                        for &rect in &self.repaint {
                            let Some(seen) = shaded.intersect(instance.header.in_own_frame(rect))
                            else {
                                continue;
                            };
                            let texels = corner.texels(seen, sigma, side);
                            if !texels.is_empty() {
                                self.spans[at] = self.spans[at].union(texels);
                            }
                        }
                    }
                    _ => tabled &= corner.shown_area(shaded, shown) <= 0.0,
                }
            }
            self.corners.push(CornerTables(codes));
            self.entries.push(if !tabled {
                ShadowEntry::General
            } else if sigma >= Self::SERIES_MIN_SIGMA {
                ShadowEntry::TablesWide
            } else {
                ShadowEntry::Tables
            });
        }
        for (used, (&table, span)) in self.keys.iter().zip(self.codes.iter().zip(&self.spans)) {
            if !span.is_empty() {
                self.tables.push(BakeTable {
                    table,
                    r: used.key.r(),
                    sigma: used.key.sigma(),
                    lo: U16Vec2::from_array(span.lo.to_array().map(texel)),
                    hi: U16Vec2::from_array(span.hi.to_array().map(texel)),
                });
            }
        }
        Census::Cur
    }

    fn decide(&mut self, placing: &mut CutoutPlacing<'_>) {
        self.keys.clear();
        self.keys.extend(
            self.next
                .iter()
                .flat_map(|shadow| shadow.uses)
                .filter(|used| used.area > 0.0),
        );
        self.keys
            .sort_unstable_by(|a, b| a.key.cmp(&b.key).then(a.area.total_cmp(&b.area)));
        let mut merged = 0;
        for at in 0..self.keys.len() {
            let used = self.keys[at];
            if merged > 0 && self.keys[merged - 1].key == used.key {
                self.keys[merged - 1].area += used.area;
            } else {
                self.keys[merged] = used;
                merged += 1;
            }
        }
        self.keys.truncate(merged);
        self.place(placing);
        self.tabled.clear();
        self.tabled.extend(
            self.keys
                .iter()
                .zip(&self.codes)
                .filter(|&(_, &code)| code != Self::NONE)
                .map(|(used, _)| used.key),
        );
    }

    pub(crate) fn tables(&self) -> &[BakeTable] {
        &self.tables
    }

    pub(crate) fn corners(&self) -> &[CornerTables] {
        &self.corners
    }

    pub(crate) fn entries(&self) -> &[ShadowEntry] {
        &self.entries
    }

    /// The code of the square table at `placement`, as `vs_shadow` carries it: the origin's `x`
    /// and `y` in [`Self::COORD_BITS`] each, then its side less one, then the page.
    pub(crate) fn code(placement: Placement) -> u32 {
        debug_assert_eq!(placement.size.x, placement.size.y, "a table is square");
        let side = u32::from(placement.size.x);
        let origin = placement.origin.as_uvec2();
        debug_assert!(
            origin.max_element() < 1 << Self::COORD_BITS,
            "a table at {origin} past the code's coordinates"
        );
        debug_assert!(
            (1..=Self::MAX_SIDE).contains(&side),
            "a table of side {side}"
        );
        debug_assert!(
            usize::from(placement.page) < MAX_PAGES,
            "a table on page {}",
            placement.page
        );
        origin.x
            | (origin.y << Self::COORD_BITS)
            | ((side - 1) << Self::SIDE_SHIFT)
            | (u32::from(placement.page) << Self::PAGE_SHIFT)
    }

    pub(crate) const fn table_page(table: u32) -> usize {
        (table >> Self::PAGE_SHIFT) as usize
    }

    pub(crate) const fn table_origin(table: u32) -> UVec2 {
        let mask = (1 << Self::COORD_BITS) - 1;
        UVec2::new(table & mask, (table >> Self::COORD_BITS) & mask)
    }

    /// A table's side for `(r, σ)`: a texel per `σ / TEXELS_PER_SIGMA` across the cutout square
    /// widened by `reach`, plus one for bilinear.
    #[expect(
        clippy::cast_sign_loss,
        reason = "a key's radius and σ are positive, so the span is too"
    )]
    fn side(key: CutoutKey) -> u32 {
        let sigma = key.sigma();
        let reach = LoweredShadowGeometry::REACH_SIGMAS * sigma + AA_HALF_WIDTH;
        ((key.r() + 2.0 * reach) * (Self::TEXELS_PER_SIGMA / sigma)) as u32 + 2
    }

    fn pays(used: KeyUse) -> bool {
        let side = Self::side(used.key);
        side <= Self::MAX_SIDE
            && used.area * Self::SHADED_NODES as f32 > (side * side * Self::BAKED_NODES) as f32
    }

    /// Places the paying tables, tallest first as a shelf fills best: a held key keeps its
    /// placement, a new one takes a use of its key's. A key that does not pay or find room keeps
    /// [`Self::NONE`].
    fn place(&mut self, placing: &mut CutoutPlacing<'_>) {
        debug_assert_eq!(
            self.mode,
            CutoutMode::Bake,
            "a plan that shades places no table"
        );
        self.codes.clear();
        self.codes.resize(self.keys.len(), Self::NONE);
        self.order.clear();
        let keys = &self.keys;
        self.order
            .extend((0..keys.len() as u32).filter(|&at| Self::pays(keys[at as usize])));
        self.order.sort_unstable_by_key(|&at| {
            let key = keys[at as usize].key;
            (Reverse(Self::side(key)), key)
        });
        for &at in &self.order {
            let key = self.keys[at as usize].key;
            let code = match self.held.binary_search(&key) {
                Ok(_) => placing.code(key),
                Err(slot) => match placing.acquire(key, Self::side(key)) {
                    Some(code) => {
                        self.held.insert(slot, key);
                        code
                    }
                    None => continue,
                },
            };
            self.codes[at as usize] = code;
        }
    }

    /// Gives back every key this plan holds, as its window closes.
    pub(crate) fn release_all(&mut self, placing: &mut CutoutPlacing<'_>) {
        for key in self.held.drain(..) {
            placing.release(key);
        }
    }

    /// Gives back the held keys its committed frame no longer tables.
    fn release_untabled(&mut self, placing: &mut CutoutPlacing<'_>) {
        let tabled = &self.last_tabled;
        self.held.retain(|&key| {
            let keep = tabled.binary_search(&key).is_ok();
            if !keep {
                placing.release(key);
            }
            keep
        });
    }

    fn census_shadow(shadow: &DrawnShadow) -> Option<CensusShadow> {
        let DrawnShadow { instance, visible } = shadow;
        let corners = Self::cutout_corners(instance)?;
        let shaded = instance.header.shaded_rect().intersect(*visible)?;
        let sigma = instance.sigma();
        let own_shaded = instance.header.own_shaded_rect();
        let shown = instance.header.in_own_frame(*visible);
        let uses = corners.map(|corner| KeyUse {
            key: CutoutKey::new(corner.r, sigma),
            area: corner.shown_area(own_shaded, shown),
        });
        uses.iter()
            .any(|used| used.area > 0.0)
            .then_some(CensusShadow { shaded, uses })
    }

    /// A shadow's corners `(tl, tr, br, bl)` as the shader cuts them, or `None` if blurred below
    /// [`Self::MIN_SIGMA`].
    fn cutout_corners(quad: &ShadowInstance) -> Option<[CutoutCorner; 4]> {
        let sigma = quad.sigma();
        if sigma.is_nan() || sigma < Self::MIN_SIGMA {
            return None;
        }
        let shadow = ShadowBox::of(quad);
        let center = quad.header.rect.center() + shadow.center;
        let reach = LoweredShadowGeometry::REACH_SIGMAS * sigma + AA_HALF_WIDTH;
        let (lo, hi) = (center - shadow.half, center + shadow.half);
        // Each square runs `r + reach` inward and `reach` outward.
        let span = |edge: f32, r: f32, inward: f32| {
            let far = edge + inward * (r + reach);
            let near = edge - inward * reach;
            (near.min(far), near.max(far))
        };
        // The arc center is `r` inward; pixels reflect against the inward direction.
        let corner = |at: usize, x_edge: f32, x_in: f32, y_edge: f32, y_in: f32| {
            let r = shadow.radius[at];
            let (x0, x1) = span(x_edge, r, x_in);
            let (y0, y1) = span(y_edge, r, y_in);
            CutoutCorner {
                r,
                region: Rect::from_min_max(Vec2::new(x0, y0), Vec2::new(x1, y1)),
                center: Vec2::new(x_edge + x_in * r, y_edge + y_in * r),
                sign: Vec2::new(-x_in, -y_in),
            }
        };
        Some([
            corner(0, lo.x, 1.0, lo.y, 1.0),
            corner(1, hi.x, -1.0, lo.y, 1.0),
            corner(2, hi.x, -1.0, hi.y, -1.0),
            corner(3, lo.x, 1.0, hi.y, -1.0),
        ])
    }
}

/// Each quad that is a shadow, `None` for another. A run's scissor cuts what the clips of its quads
/// cut and no more.
fn shadows(quads: &QuadDrawRows, viewport: Rect) -> impl Iterator<Item = Option<DrawnShadow>> + '_ {
    let rows = quads
        .key()
        .iter()
        .zip(quads.scissor())
        .zip(quads.instance());
    rows.map(move |((&key, &scissor), &quad)| {
        (key == QuadKey::Shadow).then(|| DrawnShadow {
            instance: ShadowInstance::from(quad),
            visible: scissor.map_or(viewport, |scissor| {
                let cut = viewport.intersect(Rect::from(scissor));
                cut.unwrap_or(Rect::ZERO)
            }),
        })
    })
}

/// The box whose blur a shadow paints, relative to its quad's center, with the radii fitted to it:
/// the shader's `shadow_box`, held to this by `shadow_box_follows_the_shader`.
#[derive(Clone, Copy, Debug)]
struct ShadowBox {
    center: Vec2,
    half: Vec2,
    radius: [f32; 4],
}

impl ShadowBox {
    /// A drop shadow's box is its source grown by the spread, centered on the quad; an inset
    /// shadow's is the hole, its source shrunk by the spread and moved by `offset`.
    fn of(quad: &ShadowInstance) -> Self {
        let [x, y, sigma, spread] = quad.geometry.lanes();
        let half = Vec2::new(quad.header.rect.size.w, quad.header.rect.size.h) * 0.5;
        let (center, half, spread) = if quad.kind == ShadowKind::DROP {
            let source =
                half - Vec2::splat(LoweredShadowGeometry::REACH_SIGMAS * sigma + spread.max(0.0));
            (
                Vec2::ZERO,
                (source + Vec2::splat(spread)).max(Vec2::ZERO),
                spread,
            )
        } else {
            (
                Vec2::new(x, y),
                (half - Vec2::splat(spread)).max(Vec2::ZERO),
                -spread,
            )
        };
        Self {
            center,
            half,
            radius: corners::fit(
                spread_radius(quad.header.corners.to_array(), spread),
                Size::new(2.0 * half.x, 2.0 * half.y),
            ),
        }
    }
}

const _: () = {
    let edge = PageListConfig::of(AtlasFormat::R8).page_edge;
    assert!(
        edge <= 1 << CutoutPlan::COORD_BITS,
        "a mask page's origins fit a code"
    );
    assert!(
        CutoutPlan::MAX_SIDE <= edge,
        "a mask page holds the largest table"
    );
    assert!(
        MAX_PAGES == 1 << (u32::BITS - CutoutPlan::PAGE_SHIFT),
        "a code's page bits name every page"
    );
    // `NONE` reads as a table of the largest side at the last origin a coordinate holds, past
    // every mask page's edge, so no placed table's code is all ones.
    assert!((1 << CutoutPlan::COORD_BITS) - 1 + CutoutPlan::MAX_SIDE > edge);
};

#[expect(
    clippy::cast_possible_truncation,
    reason = "a table's side is at most `MAX_SIDE`"
)]
const fn texel(at: u32) -> u16 {
    at as u16
}

fn spread_radius(r: [f32; 4], s: f32) -> [f32; 4] {
    r.map(|r| {
        if s < 0.0 {
            return (r + s).max(0.0);
        }
        let t = r / s.max(1e-30) - 1.0;
        if r >= s {
            r + s
        } else {
            r + s * (1.0 + t * t * t)
        }
    })
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::pipeline::quad_pipeline::cutout_plan::{CutoutMode, CutoutPlan};

    impl CutoutPlan {
        /// A plan that shades every corner, the reference the visual suite holds the tables to.
        pub(crate) const fn shading() -> Self {
            Self::with_mode(CutoutMode::Shade)
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::gpu::atlas::atlas_handle::Placement;
    use crate::gpu::pipeline::quad_pipeline::cutout_plan::{CutoutPlan, texel};
    use glam::U16Vec2;

    impl CutoutPlan {
        pub(crate) const fn table_side(table: u32) -> u32 {
            ((table >> Self::SIDE_SHIFT) & (Self::MAX_SIDE - 1)) + 1
        }

        /// [`Self::code`] of a `side`-square table at `(x, y)` of `page`.
        pub(crate) fn code_at(page: u8, x: u16, y: u16, side: u32) -> u32 {
            Self::code(Placement {
                page,
                origin: U16Vec2::new(x, y),
                size: U16Vec2::splat(texel(side)),
            })
        }
    }
}

#[cfg(test)]
mod tests;
