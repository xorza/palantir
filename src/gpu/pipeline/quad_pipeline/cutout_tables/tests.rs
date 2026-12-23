//! The bake into a mask page against the cutout it tabulates.

use super::*;
use crate::common::expiry_window::EXPIRY_FRAMES;
use crate::gpu::atlas::AtlasPool;
use crate::gpu::atlas::tenant::Tenant;
use crate::gpu::pipeline::quad_pipeline::QuadPipeline;
use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacing;
use crate::gpu::pipeline::quad_pipeline::cutout_plan::CutoutKey;
use crate::gpu::test_gpu::{TestGpu, headless_test_gpu};
use crate::primitives::paint::antialias::AA_HALF_WIDTH;
use crate::shape::paint::lowered_shadow::ShadowGeometry;
use glam::U16Vec2;
use std::iter;

/// What the bake's `CUTOUT_BAKE_NODES` midpoint nodes may err from the integral (`cutout_bake.wgsl`).
const NODES_ERROR: f64 = 3e-4;

/// What storing a texel in 8 bits may add: D3D's float-to-UNORM rule allows 0.6 of a step, past
/// the half step of rounding to nearest, as Dawn's tests hold every backend to it.
const STORE_ERROR: f64 = 0.6 / 255.0;

/// Midpoint nodes of the reference integral: its error falls as the square of the node count,
/// from the bake's 3e-4 at 24 to under 1e-6 here.
const REFERENCE_NODES: u32 = 512;

fn normal_cdf(v: f64) -> f64 {
    f64::midpoint(1.0, libm::erf(v * std::f64::consts::FRAC_1_SQRT_2))
}

/// `∫ Φ` from −∞ to `v`: `v·Φ(v) + φ(v)`.
fn normal_cdf_integral(v: f64) -> f64 {
    v * normal_cdf(v) + libm::exp(-0.5 * v * v) / (2.0 * std::f64::consts::PI).sqrt()
}

/// `filter_cdf` exact: a Gaussian of `sigma` convolved with the pixel box, its CDF at `u`.
fn filter_cdf(u: f64, sigma: f64) -> f64 {
    let a = f64::from(AA_HALF_WIDTH);
    sigma / (2.0 * a)
        * (normal_cdf_integral((u + a) / sigma) - normal_cdf_integral((u - a) / sigma))
}

/// `filter_pdf` exact: the pixel box's mean of the Gaussian at `u`.
fn filter_pdf(u: f64, sigma: f64) -> f64 {
    let a = f64::from(AA_HALF_WIDTH);
    (normal_cdf((u + a) / sigma) - normal_cdf((u - a) / sigma)) / (2.0 * a)
}

#[derive(Clone, Copy, Debug)]
struct Q {
    x: f64,
    y: f64,
}

/// `corner_cutout` of `shadow.wgsl` in f64, at [`REFERENCE_NODES`].
fn corner_cutout(q: Q, r: f64, sigma: f64, reach: f64) -> f64 {
    let outside = |v: f64| v < -reach || v > r + reach;
    if outside(q.x) || outside(q.y) {
        return 0.0;
    }
    let t0 = libm::asin(((q.x - reach) / r).clamp(0.0, 1.0));
    let t1 = libm::asin(((q.x + reach) / r).clamp(0.0, 1.0));
    let step = (t1 - t0) / f64::from(REFERENCE_NODES);
    let top = filter_cdf(r - q.y, sigma);
    (0..REFERENCE_NODES)
        .map(|i| {
            let t = t0 + (f64::from(i) + 0.5) * step;
            let (x, y) = (r * libm::sin(t), r * libm::cos(t));
            filter_pdf(x - q.x, sigma) * (top - filter_cdf(y - q.y, sigma)) * y
        })
        .sum::<f64>()
        * step
}

/// Two tables baked whole, each on a page of its own, hold the cutout at the `q` each texel
/// stands for (`i · σ / 10 − reach`), at every third texel each way and the last row and column,
/// within the nodes' error and an 8-bit store's, and the bake writes nothing outside them. At
/// radius 8 a σ of 16 makes `floor((8 + 2 · 64.5) · 10 / 16) + 2 = 87` texels and takes the
/// series forms; a σ of 2 makes `(8 + 2 · 8.5) · 5 + 2 = 127` and takes the difference forms. On
/// pages of 128², a 16² glyph takes the first page's top shelf, so the 87 lands below it at
/// `(0, 16)`, and the 127 finds no room left there and opens the second page. The deepest cutout
/// of each lies past the bound, so a table left at zero fails it. A staging device reads back
/// the same pages to the byte.
#[test]
fn a_baked_table_holds_the_cutout_it_tabulates() {
    let gpu = headless_test_gpu();
    let shader = QuadPipeline::SHADER.module(&gpu);
    let Baked { bakes, pages } = bake_two_tables(&gpu, &shader, PassTraffic::Drawn);
    let edge = 128;
    assert_eq!(
        bakes
            .iter()
            .map(|bake| (
                CutoutPlan::table_page(bake.table),
                CutoutPlan::table_origin(bake.table)
            ))
            .collect::<Vec<_>>(),
        [(0, UVec2::new(0, 16)), (1, UVec2::ZERO)]
    );
    for (page, bake) in bakes.iter().enumerate() {
        let texels = &pages[page];
        let origin = CutoutPlan::table_origin(bake.table);
        let (ox, oy) = (origin.x as usize, origin.y as usize);
        let side = CutoutPlan::table_side(bake.table) as usize;
        let (r, sigma) = (f64::from(bake.r), f64::from(bake.sigma));
        let reach = f64::from(ShadowGeometry::REACH_SIGMAS) * sigma + f64::from(AA_HALF_WIDTH);
        let h = sigma / f64::from(CutoutPlan::TEXELS_PER_SIGMA);
        let mut worst = 0.0_f64;
        let mut deepest = 0.0_f64;
        // Every third texel each way and the last row and column: the cutout is smooth, so a
        // stray texel strays with its neighbours, and every texel ran the test past its second.
        let samples = || (0..side).step_by(3).chain(iter::once(side - 1));
        for y in samples() {
            for x in samples() {
                let baked = f64::from(texels[(oy + y) * edge + ox + x]) / 255.0;
                let q = Q {
                    x: x as f64 * h - reach,
                    y: y as f64 * h - reach,
                };
                let cutout = corner_cutout(q, r, sigma, reach);
                worst = worst.max((baked - cutout).abs());
                deepest = deepest.max(cutout);
            }
        }
        let bound = NODES_ERROR + STORE_ERROR;
        assert!(deepest > bound, "σ = {sigma}: the deepest cutout {deepest}");
        assert!(
            worst <= bound,
            "σ = {sigma}: a texel {worst:e} from the cutout"
        );
        let outside = texels.iter().enumerate().filter(|&(at, &texel)| {
            let (x, y) = (at % edge, at / edge);
            let inside = (ox..ox + side).contains(&x) && (oy..oy + side).contains(&y);
            !inside && texel != 0
        });
        assert_eq!(outside.count(), 0, "σ = {sigma}: the bake spilled");
    }
    let staged = bake_two_tables(&gpu, &shader, PassTraffic::WholeTarget);
    assert!(
        staged.pages == pages,
        "the staged bake reads back as the drawn one, to the byte"
    );
}

#[derive(Debug)]
struct Baked {
    bakes: Vec<BakeTable>,
    pages: [Vec<u8>; 2],
}

/// [`a_baked_table_holds_the_cutout_it_tabulates`]'s two tables, baked on a device moving `traffic`.
fn bake_two_tables(gpu: &TestGpu, shader: &wgpu::ShaderModule, traffic: PassTraffic) -> Baked {
    let mut pool = AtlasPool::uniform(128, 128, 0);
    pool.allocate(AtlasFormat::R8, Tenant::Glyphs.owner(), UVec2::splat(16))
        .unwrap();
    let mut textures = AtlasTextures::new(gpu);
    let mut tables = CutoutTables::new(gpu, shader);
    tables.traffic = traffic;
    let mut placements = CutoutPlacements::default();
    let mut placing = CutoutPlacing {
        placements: &mut placements,
        pool: &mut pool,
    };
    let bakes: Vec<BakeTable> = [(8.0, 16.0, 87), (8.0, 2.0, 127)]
        .into_iter()
        .map(|(r, sigma, side)| BakeTable {
            table: placing.acquire(CutoutKey::new(r, sigma), side).unwrap(),
            r,
            sigma,
            lo: U16Vec2::ZERO,
            hi: U16Vec2::splat(side as u16),
        })
        .collect();
    tables.bakes.clone_from(&bakes);
    gpu.frame(|ctx| {
        textures.commit(ctx, &mut pool);
        tables.bake(ctx, &textures);
    });
    let pages =
        [0, 1].map(|page| gpu.read_texture(textures.page_texture(AtlasFormat::R8, page).unwrap()));
    Baked { bakes, pages }
}

/// A bake of part of a table, its texels from `lo` up to `hi`, writes those texels and no other,
/// to the same bytes on a device that draws onto its page and one that stages: of the 87 texels
/// of `(8, 16)`'s table at `(0, 16)` of a 128² page, texels `(8, 4)` up to `(40, 30)`.
#[test]
fn a_partial_bake_writes_its_span_alone() {
    let gpu = headless_test_gpu();
    let shader = QuadPipeline::SHADER.module(&gpu);
    let [drawn, staged] = [PassTraffic::Drawn, PassTraffic::WholeTarget].map(|traffic| {
        let mut pool = AtlasPool::uniform(128, 128, 0);
        pool.allocate(AtlasFormat::R8, Tenant::Glyphs.owner(), UVec2::splat(16))
            .unwrap();
        let mut textures = AtlasTextures::new(&gpu);
        let mut tables = CutoutTables::new(&gpu, &shader);
        tables.traffic = traffic;
        let mut placements = CutoutPlacements::default();
        let table = CutoutPlacing {
            placements: &mut placements,
            pool: &mut pool,
        }
        .acquire(CutoutKey::new(8.0, 16.0), 87)
        .unwrap();
        tables.bakes.push(BakeTable {
            table,
            r: 8.0,
            sigma: 16.0,
            lo: U16Vec2::new(8, 4),
            hi: U16Vec2::new(40, 30),
        });
        gpu.frame(|ctx| {
            textures.commit(ctx, &mut pool);
            tables.bake(ctx, &textures);
        });
        gpu.read_texture(textures.page_texture(AtlasFormat::R8, 0).unwrap())
    });
    let written: Vec<usize> = drawn
        .iter()
        .enumerate()
        .filter(|&(_, &texel)| texel != 0)
        .map(|(at, _)| at)
        .collect();
    let span = |at: usize| {
        let (x, y) = (at % 128, at / 128);
        (8..40).contains(&x) && (16 + 4..16 + 30).contains(&y)
    };
    assert!(!written.is_empty());
    assert!(written.iter().all(|&at| span(at)), "the bake left its span");
    assert!(
        staged == drawn,
        "the staged bake reads back as the drawn one"
    );
}

/// Frames that bake nothing step the bake's instances down: 17 bakes grow the 16 they were made
/// at to 32, and two expiry windows with none return to 16.
#[test]
fn frames_with_no_bake_step_the_instances_down() {
    let gpu = headless_test_gpu();
    let shader = QuadPipeline::SHADER.module(&gpu);
    let mut pool = AtlasPool::uniform(128, 128, 0);
    let mut textures = AtlasTextures::new(&gpu);
    let mut tables = CutoutTables::new(&gpu, &shader);
    let mut placements = CutoutPlacements::default();
    let table = CutoutPlacing {
        placements: &mut placements,
        pool: &mut pool,
    }
    .acquire(CutoutKey::new(8.0, 16.0), 87)
    .unwrap();
    let bake = BakeTable {
        table,
        r: 8.0,
        sigma: 16.0,
        lo: U16Vec2::ZERO,
        hi: U16Vec2::ONE,
    };
    let mut frame = |bakes: &[BakeTable]| {
        tables.bakes.clear();
        tables.bakes.extend_from_slice(bakes);
        gpu.frame(|ctx| {
            textures.commit(ctx, &mut pool);
            tables.bake(ctx, &textures);
        });
        tables.tables.capacity()
    };
    assert_eq!(frame(&[bake; 17]), 32);
    for _ in 1..2 * EXPIRY_FRAMES {
        frame(&[]);
    }
    assert_eq!(frame(&[]), 16);
}
