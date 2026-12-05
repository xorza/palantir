use crate::cascade::blur_plan::BlurPlan;
use crate::cascade::blur_plan::internals::{mirror, reference_tent};
use crate::common::expiry_window::EXPIRY_FRAMES;
use crate::gpu::backdrop::backdrop_blur::{
    BackdropBlur, BlurJob, BlurParams, JobLayout, LEVEL_FORMAT, LevelsExtent, ResidualLoop,
    ResultTarget,
};
use crate::gpu::device::pass_traffic::PassTraffic;
use crate::gpu::pipeline::effect_pipeline::backdrop_groups::ResultTexture;
use crate::gpu::resource::decaying_texture::Extent;
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::gpu::test_gpu::{TestGpu, headless_test_gpu};
use crate::gpu::texel;
use crate::gpu::texel::TargetFormat;
use crate::internals::srgb_reference;
use crate::primitives::geometry::urect::URect;
use crate::primitives::math::libm_ext::Libm;
use glam::{IVec2, UVec2};
use half::f16;
use std::mem::offset_of;
use std::ops::Range;

/// Odd on one side, so a level's last texel straddles the surface's edge.
const SURFACE: UVec2 = UVec2::new(97, 64);
const FORMAT: TargetFormat = TargetFormat::RGBA8_SRGB;

/// A capture format that filters, whose tents fetch bilinearly, and one that does not without
/// `FLOAT32_FILTERABLE`, whose tents load.
fn formats() -> [TargetFormat; 2] {
    [FORMAT, TargetFormat::new(wgpu::TextureFormat::Rgba32Float)]
}
/// One past each level boundary, and either side of the first: full resolution, then one, two
/// and three halvings.
const SIGMAS: [f32; 5] = [1.5, 4.0, 4.01, 10.0, 20.0];

/// Bytes of a capture with every kind of detail a blur meets: a lone bright pixel, a hard edge
/// and a thin line on a field of pseudo-random noise, each channel its own.
fn capture_pixels() -> Vec<[u8; 4]> {
    pixels_of(SURFACE)
}

/// [`capture_pixels`] over a surface of `surface` px.
fn pixels_of(surface: UVec2) -> Vec<[u8; 4]> {
    let mut pixels = Vec::with_capacity((surface.x * surface.y) as usize);
    for y in 0..surface.y {
        for x in 0..surface.x {
            let noise = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) >> 7;
            let mut px = [
                (noise & 0x7f) as u8,
                ((noise >> 8) & 0x7f) as u8,
                ((noise >> 16) & 0x7f) as u8,
                255,
            ];
            if x >= 60 {
                px[0] = 255;
            }
            if y == 20 {
                px[1] = 255;
            }
            if (x, y) == (30, 40) {
                px = [255; 4];
            }
            pixels.push(px);
        }
    }
    pixels
}

fn srgb_decode(byte: u8) -> f64 {
    srgb_reference::decode(f64::from(byte) / 255.0)
}

/// One channel of a 2D image, row-major.
#[derive(Clone, Debug)]
struct Plane {
    size: UVec2,
    values: Vec<f64>,
}

impl Plane {
    fn at(&self, x: u32, y: u32) -> f64 {
        self.values[(y * self.size.x + x) as usize]
    }

    /// `op` along every row, then along every column.
    fn separable(&self, op: impl Fn(&[f64]) -> Vec<f64>) -> Self {
        let rows: Vec<Vec<f64>> = self.values.chunks(self.size.x as usize).map(&op).collect();
        let width = rows[0].len();
        let columns: Vec<Vec<f64>> = (0..width)
            .map(|x| op(&rows.iter().map(|row| row[x]).collect::<Vec<_>>()))
            .collect();
        let height = columns[0].len();
        Self {
            size: UVec2::new(width as u32, height as u32),
            values: (0..height)
                .flat_map(|y| columns.iter().map(move |column| column[y]))
                .collect(),
        }
    }
}

/// The blurred last level, channel by channel, from the reference arithmetic.
fn reference(plan: BlurPlan, pixels: &[[u8; 4]]) -> [Plane; 4] {
    [0, 1, 2, 3].map(|c| {
        let capture = Plane {
            size: SURFACE,
            values: pixels
                .iter()
                .map(|px| {
                    if c == 3 {
                        f64::from(px[3]) / 255.0
                    } else {
                        srgb_decode(px[c])
                    }
                })
                .collect(),
        };
        let mut level = capture;
        for _ in 0..plan.levels() {
            level = level.separable(reference_tent);
        }
        level.separable(|line| plan.reference_residual(line))
    })
}

/// Run `jobs` over the capture `pixels`, into a `dest_size` destination read back whole. The
/// capture takes the jobs' format: `Rgba32Float` holds each byte's linear value.
fn blur(gpu: &TestGpu, pixels: &[[u8; 4]], jobs: &[BlurJob], dest_size: UVec2) -> Vec<[f32; 4]> {
    let residual = ResidualLoop::of(&gpu.device.adapter_info());
    blur_with(gpu, residual, pixels, jobs, dest_size)
}

/// [`blur`] with the residual's loop shaped `residual`, whatever the device takes.
fn blur_with(
    gpu: &TestGpu,
    residual: ResidualLoop,
    pixels: &[[u8; 4]],
    jobs: &[BlurJob],
    dest_size: UVec2,
) -> Vec<[f32; 4]> {
    let mut engine = BackdropBlur::with_loop(gpu, TextureBinding::new(gpu).sampler(), residual);
    blur_on(gpu, &mut engine, pixels, jobs, dest_size)
}

/// [`blur`] on `engine`.
fn blur_on(
    gpu: &TestGpu,
    engine: &mut BackdropBlur,
    pixels: &[[u8; 4]],
    jobs: &[BlurJob],
    dest_size: UVec2,
) -> Vec<[f32; 4]> {
    let format = jobs[0].format;
    engine.capture_view(gpu, format, SURFACE);
    let capture = &engine.captures[0].target().texture;
    let linear: Vec<[f32; 4]> = pixels
        .iter()
        .map(|px| {
            [
                srgb_decode(px[0]) as f32,
                srgb_decode(px[1]) as f32,
                srgb_decode(px[2]) as f32,
                f32::from(px[3]) / 255.0,
            ]
        })
        .collect();
    let (bytes, texel): (&[u8], u32) = if format == FORMAT {
        (bytemuck::cast_slice(pixels), 4)
    } else {
        (bytemuck::cast_slice(&linear), 16)
    };
    gpu.queue.write_texture(
        capture.as_image_copy(),
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(SURFACE.x * texel),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: SURFACE.x,
            height: SURFACE.y,
            depth_or_array_layers: 1,
        },
    );
    let dest = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test.backdrop.dest"),
        size: wgpu::Extent3d {
            width: dest_size.x,
            height: dest_size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: LEVEL_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = dest.create_view(&wgpu::TextureViewDescriptor::default());
    gpu.frame(|ctx| {
        engine.run(
            ctx,
            jobs,
            ResultTarget {
                texture: &dest,
                view: &view,
            },
        );
    });
    read_f16(gpu, &dest)
}

fn read_f16(gpu: &TestGpu, texture: &wgpu::Texture) -> Vec<[f32; 4]> {
    let bytes = gpu.read_texture(texture);
    let halves: &[f16] = bytemuck::cast_slice(&bytes);
    halves
        .as_chunks::<4>()
        .0
        .iter()
        .map(|t| t.map(f16::to_f32))
        .collect()
}

/// The whole surface as one job, from a capture of `format`.
fn whole(plan: BlurPlan, dest_origin: UVec2, format: TargetFormat) -> BlurJob {
    BlurJob {
        plan,
        surface: SURFACE,
        format,
        region: plan
            .region(URect::new(0, 0, SURFACE.x, SURFACE.y), SURFACE)
            .unwrap(),
        dest: ResultTexture::Page(0),
        dest_origin,
        footprint: URect::new(0, 0, SURFACE.x, SURFACE.y),
    }
}

/// One job over the whole of a `surface` px surface.
fn whole_of(plan: BlurPlan, surface: UVec2) -> BlurJob {
    BlurJob {
        surface,
        region: plan
            .region(URect::new(0, 0, surface.x, surface.y), surface)
            .unwrap(),
        footprint: URect::new(0, 0, surface.x, surface.y),
        ..whole(plan, UVec2::ZERO, FORMAT)
    }
}

/// Lay `jobs` out on `engine` as one batch, as a frame of them does, with nothing encoded.
fn prepare_on(gpu: &TestGpu, engine: &mut BackdropBlur, jobs: &[BlurJob]) {
    gpu.frame(|ctx| {
        let all = 0..jobs.len();
        engine.prepare(
            ctx,
            jobs,
            (!jobs.is_empty()).then_some(all).into_iter(),
            None,
        );
    });
}

/// The textures a frame's blurs share step down at the end of an expiry window to the most its
/// frames read, and go where none read them. A 600 × 400 capture grows to whole granules, 768 ×
/// 512; the window it fell in keeps it, the next window of 97 × 64 frames steps it down to
/// 256 × 256, and a window of frames with no blur drops the capture, the levels and the scratch.
#[test]
fn the_shared_textures_expire_after_idle() {
    let gpu = headless_test_gpu();
    let mut engine = BackdropBlur::new(&gpu, TextureBinding::new(&gpu).sampler());
    let plan = BlurPlan::new(10.0);
    assert!(plan.levels() > 0, "fixture: a blur that halves");
    let capture = |engine: &BackdropBlur| {
        engine
            .captures
            .iter()
            .map(|c| texel::size(&c.target().texture))
            .collect::<Vec<_>>()
    };
    let large = UVec2::new(600, 400);
    prepare_on(&gpu, &mut engine, &[whole_of(plan, large)]);
    assert_eq!(capture(&engine), [UVec2::new(768, 512)]);
    for _ in 1..EXPIRY_FRAMES {
        prepare_on(&gpu, &mut engine, &[whole_of(plan, SURFACE)]);
    }
    assert_eq!(
        capture(&engine),
        [UVec2::new(768, 512)],
        "its window read it"
    );
    for _ in 0..EXPIRY_FRAMES {
        prepare_on(&gpu, &mut engine, &[whole_of(plan, SURFACE)]);
    }
    assert_eq!(capture(&engine), [UVec2::splat(256)], "stepped down");
    assert_eq!(
        engine.slots[0].params.source_max,
        IVec2::splat(255),
        "the frame that stepped it down bounds its reads by the texture it binds",
    );
    assert!(engine.levels.get().is_some() && engine.scratch.get().is_some());
    let scratch = texel::size(&engine.scratch.get().unwrap().texture);
    assert_eq!(scratch, UVec2::splat(256), "the scratch steps down too");
    for _ in 0..EXPIRY_FRAMES {
        prepare_on(&gpu, &mut engine, &[]);
    }
    assert!(capture(&engine).is_empty(), "no frame read a capture");
    assert!(engine.levels.get().is_none() && engine.scratch.get().is_none());
}

/// The GPU passes match the reference arithmetic on every texel the job writes, its apron
/// mirrored past the surface's edges included. Each stored stage rounds to `f16`, half an ulp
/// relative, 2⁻¹¹: the levels, the scratch and the result, `levels + 2` stores of values no
/// larger than 1. The capture's sRGB decode is exact to `f32`, far inside that. A capture that
/// filters and one that does not run the tents' two paths.
#[test]
fn the_passes_match_the_reference_arithmetic() {
    let gpu = headless_test_gpu();
    let pixels = capture_pixels();
    for (format, sigma) in formats()
        .into_iter()
        .flat_map(|format| SIGMAS.map(|sigma| (format, sigma)))
    {
        let plan = BlurPlan::new(sigma);
        let job = whole(plan, UVec2::new(3, 5), format);
        let dest = job.dest_rect();
        let got = blur(&gpu, &pixels, &[job], dest.max());
        let want = reference(plan, &pixels);
        let tolerance = f64::from(plan.levels() + 2) * 2f64.libm_powi(-11);
        let apron = i64::from(plan.apron());
        let level = want[0].size;
        for y in 0..dest.size.y {
            for x in 0..dest.size.x {
                let lx = mirror(i64::from(x) - apron, level.x as usize) as u32;
                let ly = mirror(i64::from(y) - apron, level.y as usize) as u32;
                let texel = got[((dest.min.y + y) * dest.max().x + dest.min.x + x) as usize];
                for (c, plane) in want.iter().enumerate() {
                    let (g, w) = (f64::from(texel[c]), plane.at(lx, ly));
                    assert!(
                        (g - w).abs() <= tolerance,
                        "{format:?} σ {sigma}: texel ({x}, {y}) channel {c} is {g}, want {w}"
                    );
                }
            }
        }
    }
}

/// The residual's two loops write the same texels bit for bit, inside the level and across its
/// mirrored edges, from a capture that filters and one that does not. Broadcom takes one loop,
/// every other vendor two.
#[test]
fn the_residuals_loops_write_the_same_texels() {
    let gpu = headless_test_gpu();
    let pixels = capture_pixels();
    for (format, sigma) in formats()
        .into_iter()
        .flat_map(|format| SIGMAS.map(|sigma| (format, sigma)))
    {
        let job = whole(BlurPlan::new(sigma), UVec2::new(3, 5), format);
        let size = job.dest_rect().max();
        let bits = |residual| {
            blur_with(&gpu, residual, &pixels, &[job], size)
                .into_iter()
                .map(|texel| texel.map(f32::to_bits))
                .collect::<Vec<_>>()
        };
        assert!(
            bits(ResidualLoop::One) == bits(ResidualLoop::Windowed),
            "{format:?} σ {sigma}"
        );
    }
    let info = |vendor| wgpu::AdapterInfo {
        vendor,
        ..wgpu::AdapterInfo::new(wgpu::DeviceType::IntegratedGpu, wgpu::Backend::Vulkan)
    };
    assert_eq!(ResidualLoop::of(&info(0x14E4)), ResidualLoop::One);
    for vendor in [0x1002, 0x10DE, 0x8086, 0x13B5, 0x5143, 0] {
        assert_eq!(ResidualLoop::of(&info(vendor)), ResidualLoop::Windowed);
    }
}

/// A region inside another gives the texels of its own backdrop, the region shrunk by the reach,
/// the same values bit for bit, wherever the two results and their places in the scratch land, the
/// two drawn in the same passes: every read lands on the lattice's texels at a fixed phase, so the
/// arithmetic does not depend on where a pass's target sits.
#[test]
fn a_larger_region_gives_a_backdrops_texels_bit_for_bit() {
    let gpu = headless_test_gpu();
    let pixels = capture_pixels();
    for sigma in [1.5f32, 4.01] {
        let plan = BlurPlan::new(sigma);
        let lattice = plan.lattice();
        let reach = plan.reach().div_ceil(lattice);
        let big = whole(plan, UVec2::ZERO, FORMAT);
        let backdrop = URect::new(2 * reach, reach, 4, 3);
        let small = BlurJob {
            region: URect::from_min_max(
                backdrop.min - UVec2::splat(reach),
                backdrop.max() + UVec2::splat(reach),
            ),
            dest_origin: UVec2::new(1, big.dest_rect().max().y + 2),
            ..big
        };
        let dest = big.dest_rect().union(small.dest_rect());
        let got = blur(&gpu, &pixels, &[big, small], dest.max());
        let width = dest.max().x;
        let apron = plan.apron();
        for y in backdrop.min.y..backdrop.max().y {
            for x in backdrop.min.x..backdrop.max().x {
                let in_big = got[((y + apron) * width + x + apron) as usize];
                let local = UVec2::new(x, y) - small.region.min + UVec2::splat(apron);
                let at = small.dest_origin + local;
                let in_small = got[(at.y * width + at.x) as usize];
                assert_eq!(in_big, in_small, "σ {sigma}: texel ({x}, {y})");
            }
        }
    }
}

/// `BlurParams` lies as `blur.wgsl` declares it, which a uniform binding reads unchecked: its
/// taps start on the 16 bytes a `vec4` array aligns to, past the radius and its pad.
#[test]
fn blur_params_lie_as_the_shader_reads_them() {
    BackdropBlur::SHADER.assert_struct_layout(
        "BlurParams",
        size_of::<BlurParams>(),
        &[
            (
                "target_to_lattice",
                offset_of!(BlurParams, target_to_lattice),
            ),
            ("level_size", offset_of!(BlurParams, level_size)),
            ("source_origin", offset_of!(BlurParams, source_origin)),
            ("source_max", offset_of!(BlurParams, source_max)),
            ("radius", offset_of!(BlurParams, radius)),
            ("taps", offset_of!(BlurParams, taps)),
        ],
    );
}

/// What [`blur_batches`] gives: every texel of each destination page the jobs name, from page 0,
/// rows of `width` texels, each page the size that holds every job's texels; and where the blur
/// laid each job out.
#[derive(Debug)]
struct Blurred {
    pages: Vec<Vec<[f32; 4]>>,
    layouts: Vec<JobLayout>,
}

/// Blur `jobs` over `color` in `batches`, each batch's captures copied before its passes, as the
/// main pass breaks, on a device whose passes move `traffic`.
fn blur_batches(
    gpu: &TestGpu,
    color: &wgpu::Texture,
    jobs: &[BlurJob],
    batches: &[Range<usize>],
    traffic: PassTraffic,
) -> Blurred {
    let page_of = |dest: ResultTexture| match dest {
        ResultTexture::Page(page) => usize::from(page),
        ResultTexture::Scratch(_) => unreachable!("a test blurs into pages"),
    };
    let pages = jobs.iter().map(|job| page_of(job.dest)).max().unwrap_or(0) + 1;
    let dest_size = jobs
        .iter()
        .fold(URect::ZERO, |all, job| all.union(job.dest_rect()))
        .max();
    let dest = || {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.backdrop.dest"),
            size: wgpu::Extent3d {
                width: dest_size.x,
                height: dest_size.y,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LEVEL_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let dests: Vec<wgpu::Texture> = (0..pages).map(|_| dest()).collect();
    let views: Vec<wgpu::TextureView> = dests
        .iter()
        .map(|dest| dest.create_view(&wgpu::TextureViewDescriptor::default()))
        .collect();
    let mut engine = BackdropBlur::new(gpu, TextureBinding::new(gpu).sampler());
    engine.traffic = traffic;
    gpu.frame(|ctx| {
        engine.prepare(ctx, jobs, batches.iter().cloned(), None);
        for batch in batches {
            for at in batch.clone() {
                engine.copy_capture(ctx.encoder, at, color);
            }
            engine.encode(ctx.encoder, batch.clone(), |dest| ResultTarget {
                texture: &dests[page_of(dest)],
                view: &views[page_of(dest)],
            });
        }
    });
    Blurred {
        pages: dests.iter().map(|dest| read_f16(gpu, dest)).collect(),
        layouts: engine.laid.iter().map(|laid| laid.layout).collect(),
    }
}

/// A backdrop's job copies only its footprint, into a capture and levels that start at the first
/// texel it reads, and gives the backdrop's texels of the whole surface's job bit for bit: the
/// origins move every read by whole texels of its level. The capture starts at the footprint, and
/// the levels at the region's first texel of level 1, `region.min · 2^(levels − 1)`, both inside a
/// surface large enough that each misses its origin. Two backdrops of 1 and 3 levels in one batch
/// share levels that start at a multiple of 4 of level 1, so each mip starts at a whole texel of
/// its level, and give the texels each gives alone.
#[test]
fn a_backdrop_blurs_from_its_footprint_alone() {
    const LARGE: UVec2 = UVec2::new(320, 256);
    let gpu = headless_test_gpu();
    let color = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test.backdrop.color"),
        size: wgpu::Extent3d {
            width: LARGE.x,
            height: LARGE.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT.get(),
        usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    gpu.queue.write_texture(
        color.as_image_copy(),
        bytemuck::cast_slice(&pixels_of(LARGE)),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(LARGE.x * 4),
            rows_per_image: None,
        },
        color.size(),
    );
    let surface = URect::new(0, 0, LARGE.x, LARGE.y);
    let backdrop = URect::new(150, 120, 9, 7);
    let job_of = |plan: BlurPlan, footprint: URect| BlurJob {
        plan,
        surface: LARGE,
        format: FORMAT,
        footprint,
        region: plan.region(footprint, LARGE).unwrap(),
        dest: ResultTexture::Page(0),
        dest_origin: UVec2::ZERO,
    };
    let backdrop_job = |plan: BlurPlan, backdrop: URect| {
        let reach = UVec2::splat(plan.reach());
        let footprint = URect::from_min_max(backdrop.min - reach, backdrop.max() + reach);
        job_of(plan, footprint.clamp_to(surface))
    };
    // The texels of `backdrop` at the last level, in the result of `job` read from `got`.
    let backdrop_texels = |got: &[[f32; 4]], width: u32, job: BlurJob, backdrop: URect| {
        let (lattice, apron) = (job.plan.lattice(), job.plan.apron());
        let mut texels = Vec::new();
        for y in backdrop.min.y / lattice..backdrop.max().y.div_ceil(lattice) {
            for x in backdrop.min.x / lattice..backdrop.max().x.div_ceil(lattice) {
                let at = job.dest_origin + UVec2::new(x, y) - job.region.min + UVec2::splat(apron);
                texels.push(got[(at.y * width + at.x) as usize]);
            }
        }
        texels
    };
    let width = |jobs: &[BlurJob]| {
        jobs.iter()
            .map(|job| job.dest_rect().max().x)
            .max()
            .unwrap()
    };
    for sigma in SIGMAS {
        let plan = BlurPlan::new(sigma);
        let whole = job_of(plan, surface);
        let alone = BlurJob {
            dest_origin: UVec2::new(0, whole.dest_rect().max().y),
            ..backdrop_job(plan, backdrop)
        };
        let jobs = [whole, alone];
        let mut blurred = blur_batches(&gpu, &color, &jobs, &[0..1, 1..2], PassTraffic::Drawn);
        let got = blurred.pages.remove(0);
        let laid = blurred.layouts[1];
        assert_eq!(laid.capture_origin, alone.footprint.min, "σ {sigma}");
        assert_ne!(laid.capture_origin, UVec2::ZERO, "σ {sigma}");
        if let Some(past_first) = plan.levels().checked_sub(1) {
            let first = alone.region.min << u32::from(past_first);
            assert_eq!(laid.levels_origin, first, "σ {sigma}");
            assert_ne!(first.min_element(), 0, "σ {sigma}");
        }
        let w = width(&jobs);
        assert_eq!(
            backdrop_texels(&got, w, whole, backdrop),
            backdrop_texels(&got, w, alone, backdrop),
            "σ {sigma}"
        );
    }

    let left = URect::new(50, 40, 9, 7);
    let (shallow, deep) = (
        backdrop_job(BlurPlan::new(4.01), left),
        backdrop_job(BlurPlan::new(20.0), backdrop),
    );
    assert_eq!((shallow.plan.levels(), deep.plan.levels()), (1, 3));
    let deep = BlurJob {
        dest_origin: UVec2::new(0, shallow.dest_rect().max().y),
        ..deep
    };
    let apart = [shallow, deep];
    let got_apart = blur_batches(&gpu, &color, &apart, &[0..1, 1..2], PassTraffic::Drawn)
        .pages
        .remove(0);
    let together = [shallow, deep];
    #[expect(
        clippy::single_range_in_vec_init,
        reason = "one batch of both jobs, not the jobs' indices"
    )]
    let mut blurred = blur_batches(&gpu, &color, &together, &[0..2], PassTraffic::Drawn);
    let got_together = blurred.pages.remove(0);
    let levels_origin = blurred.layouts[0].levels_origin;
    assert_eq!(levels_origin, blurred.layouts[1].levels_origin, "one batch");
    // Level 1 starts at the shallow backdrop's region, (50, 40) − 22 halved: (14, 9); and at the
    // deep one's times 4: (5, 1) · 4 = (20, 4). The batch's levels start at the smaller, (14, 4),
    // floored to a multiple of 4: (12, 4).
    assert_eq!(shallow.region.min, UVec2::new(14, 9));
    assert_eq!(deep.region.min, UVec2::new(5, 1));
    assert_eq!(levels_origin, UVec2::new(12, 4));
    let w = width(&apart);
    for (job, backdrop) in [(0, left), (1, backdrop)] {
        assert_eq!(
            backdrop_texels(&got_apart, w, apart[job], backdrop),
            backdrop_texels(&got_together, w, together[job], backdrop),
            "job {job}"
        );
    }

    // The deep job of the same batch on a page of its own, at the same texels: the down pass
    // writes each page in a pass of its own, each job's texels as one destination holds them, and
    // the first page keeps none of the deep job's.
    let paged = [
        shallow,
        BlurJob {
            dest: ResultTexture::Page(1),
            ..deep
        },
    ];
    #[expect(
        clippy::single_range_in_vec_init,
        reason = "one batch of both jobs, not the jobs' indices"
    )]
    let Blurred {
        pages: got_paged,
        layouts,
    } = blur_batches(&gpu, &color, &paged, &[0..2], PassTraffic::Drawn);
    let drawn_places: Vec<UVec2> = layouts.iter().map(|laid| laid.scratch_origin).collect();
    assert_eq!(
        backdrop_texels(&got_paged[0], w, paged[0], left),
        backdrop_texels(&got_together, w, together[0], left),
        "the shallow job on page 0"
    );
    assert_eq!(
        backdrop_texels(&got_paged[1], w, paged[1], backdrop),
        backdrop_texels(&got_together, w, together[1], backdrop),
        "the deep job on page 1"
    );
    assert!(
        backdrop_texels(&got_paged[0], w, paged[1], backdrop)
            .iter()
            .all(|texel| *texel == [0.0; 4]),
        "page 0 holds none of the deep job"
    );

    // A device whose passes move their whole target draws each job's second axis into its
    // staging target, one pass for both, and copies each onto its page: every texel of both pages
    // as the drawn pass gives it.
    #[expect(
        clippy::single_range_in_vec_init,
        reason = "one batch of both jobs, not the jobs' indices"
    )]
    let Blurred {
        pages: got_staged,
        layouts,
    } = blur_batches(&gpu, &color, &paged, &[0..2], PassTraffic::WholeTarget);
    assert!(
        got_staged == got_paged,
        "the staged pages read back as the drawn ones"
    );
    // Drawn, a job's place in the scratch holds its region, so the deep job's shelf starts below
    // the shallow one's 26 rows, rounded to a shelf's 4: row 28. Staged, it holds the job's result,
    // its region and an apron of 2 a side, which its second axis takes in the staging target: 30
    // rows, rounded to 32.
    assert_eq!(shallow.region.size, UVec2::new(27, 26));
    assert_eq!(shallow.dest_rect().size, UVec2::new(31, 30));
    assert_eq!(drawn_places, [UVec2::ZERO, UVec2::new(0, 28)]);
    let staged_places: Vec<UVec2> = layouts.iter().map(|laid| laid.scratch_origin).collect();
    assert_eq!(staged_places, [UVec2::ZERO, UVec2::new(0, 32)]);
}

/// A batch whose regions overflow the scratch runs its residual in rounds, each packing the
/// scratch from empty, and gives each job the texels it gives in one round. Two whole-surface jobs
/// of 97 × 64 texels at σ 1.5, full resolution, fit a scratch of 128 texels side by side only in
/// height: under a 128 edge the second lands below the first, and under a 97 edge it takes a
/// second round at the scratch's origin. The scratch then stays at the edge.
#[test]
fn a_batch_past_the_scratch_runs_in_rounds() {
    let gpu = headless_test_gpu();
    let pixels = capture_pixels();
    let plan = BlurPlan::new(1.5);
    assert_eq!(plan.levels(), 0);
    let first = whole(plan, UVec2::ZERO, FORMAT);
    let second = BlurJob {
        dest_origin: UVec2::new(0, first.dest_rect().max().y),
        ..first
    };
    let size = second.dest_rect().max();
    let run = |edge: u16| {
        let jobs = [first, second];
        let mut engine = BackdropBlur::new(&gpu, TextureBinding::new(&gpu).sampler());
        engine.cap(u32::from(edge));
        let got = blur_on(&gpu, &mut engine, &pixels, &jobs, size);
        let scratch = texel::size(&engine.scratch.get().unwrap().texture);
        assert!(
            scratch.max_element() <= u32::from(edge),
            "{scratch} past {edge}"
        );
        let places: Vec<(u32, UVec2)> = engine
            .laid
            .iter()
            .map(|laid| (laid.layout.scratch_round, laid.layout.scratch_origin))
            .collect();
        (places, got)
    };
    let (one, got_one) = run(128);
    assert_eq!(one, [(0, UVec2::ZERO), (0, UVec2::new(0, 64))]);
    let (two, got_two) = run(97);
    assert_eq!(two, [(0, UVec2::ZERO), (1, UVec2::ZERO)]);
    assert!(
        got_one == got_two,
        "the rounds give the texels of one round"
    );
    let half = (first.dest_rect().size.x * first.dest_rect().size.y) as usize;
    assert!(
        got_two[..half] == got_two[half..],
        "the jobs blur the same pixels"
    );
}

/// Levels hold a need only with as many levels and as many texels of level 1; growing takes the
/// larger count and rounds level 1 so its last mip divides it: 300 × 10 over 3 levels takes
/// 512 × 256, a whole number of 4-texel mips, and a need of 2 levels over held 3 keeps 3.
#[test]
fn levels_grow_to_the_larger_count_and_hold_by_both() {
    let levels = |x, y, mips| LevelsExtent {
        first: UVec2::new(x, y),
        mips,
    };
    let held = LevelsExtent::NONE.grown(levels(300, 10, 3), 16_384);
    assert_eq!(held, levels(512, 256, 3));
    assert!(held.holds(levels(512, 256, 3)));
    assert!(held.holds(levels(100, 100, 2)));
    assert!(!held.holds(levels(100, 100, 4)), "one level more");
    assert!(!held.holds(levels(513, 10, 1)), "one texel wider");
    assert_eq!(held.grown(levels(10, 10, 2), 16_384), held);
    assert_eq!(held.union(levels(600, 1, 1)), levels(600, 256, 3));
}
