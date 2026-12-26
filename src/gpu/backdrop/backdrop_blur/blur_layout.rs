//! Where a frame's blurs lie in the textures they share, worked out with no device.

use crate::gpu::backdrop::backdrop_blur::BlurJob;
use crate::gpu::device::pass_traffic::PassTraffic;
use crate::gpu::pipeline::effect_pipeline::backdrop_groups::ResultTexture;
use crate::gpu::resource::decaying_texture::Extent;
use crate::gpu::resource::shelf_packer::ShelfPacker;
use crate::gpu::texel::TargetFormat;
use crate::primitives::geometry::urect::URect;
use glam::UVec2;
use std::ops::Range;

/// The places of a frame's jobs in the capture, the levels and the scratch, apart from the passes
/// that read them. Refused: a split of the passes as well, which share the textures and the
/// parameters.
///
/// None passes the
/// device's edge: the capture and levels hold one surface; the scratch packs regions side by side,
/// which a batch can have more of than one edge holds, so its residual runs in rounds.
#[derive(Debug)]
pub(super) struct BlurLayout {
    laid: Vec<LaidJob>,
    scratch: ShelfPacker,
    /// Where a pass moves its whole target, the second axis of a result on a page draws into the
    /// staging target, copied onto the page after.
    traffic: PassTraffic,
}

impl BlurLayout {
    pub(super) const fn within(ceiling: u32, traffic: PassTraffic) -> Self {
        Self {
            laid: Vec::new(),
            scratch: ShelfPacker::within(ceiling),
            traffic,
        }
    }

    /// The jobs of the last [`Self::lay_out`], in its order.
    pub(super) fn jobs(&self) -> &[LaidJob] {
        &self.laid
    }

    /// Lay out `jobs` in `batches`, the jobs whose passes are recorded together, which cover them
    /// in order; report the most a batch reads of each texture.
    pub(super) fn lay_out(
        &mut self,
        jobs: &[BlurJob],
        batches: impl Iterator<Item = Range<usize>>,
        zero: LevelZeroFrom,
    ) -> BlurNeeds {
        self.laid.clear();
        let mut slots = 0;
        self.laid.extend(jobs.iter().map(|&job| {
            let first_slot = slots;
            slots += usize::from(job.plan.levels()) + 2;
            LaidJob {
                job,
                layout: JobLayout {
                    first_slot,
                    ..JobLayout::default()
                },
            }
        }));
        let mut needs = BlurNeeds::default();
        let mut laid_out = 0;
        for batch in batches {
            debug_assert_eq!(batch.start, laid_out, "batches cover the jobs in order");
            laid_out = batch.end;
            needs = needs.max(self.lay_out_batch(batch, zero));
        }
        debug_assert_eq!(laid_out, jobs.len(), "batches cover the jobs");
        needs
    }

    /// Give the jobs of `batch` their capture and levels origins at the first texel the batch
    /// reads of each, and each its round and place in the scratch; report what the batch reads.
    fn lay_out_batch(&mut self, batch: Range<usize>, zero: LevelZeroFrom) -> BlurNeeds {
        let Self {
            laid,
            scratch,
            traffic,
        } = self;
        let traffic = *traffic;
        let batch = &mut laid[batch];
        let first = batch[0].job;
        let mut needs = BlurNeeds::default();
        let capture_origin = match zero {
            LevelZeroFrom::Target => UVec2::ZERO,
            LevelZeroFrom::Capture => {
                let footprints = batch
                    .iter()
                    .map(|laid| laid.job.footprint)
                    .reduce(URect::union)
                    .expect("a batch holds a job");
                needs.capture = Some((first.format, footprints.size));
                footprints.min
            }
        };
        let deepest = batch
            .iter()
            .map(|laid| laid.job.plan.levels())
            .max()
            .unwrap_or(0);
        let levels_origin = batch
            .iter()
            .map(|laid| laid.job)
            .filter(|job| job.plan.levels() > 0)
            .map(|job| level_region(job.region, job.plan.levels(), 1, job.surface))
            .reduce(URect::union)
            .map_or(UVec2::ZERO, |window| {
                let align = 1 << (deepest - 1);
                let origin = window.min / align * align;
                needs.levels = LevelsExtent {
                    first: window.max() - origin,
                    mips: deepest,
                };
                origin
            });
        let mut round = 0;
        scratch.clear();
        for LaidJob { job, layout } in batch {
            layout.capture_origin = capture_origin;
            layout.levels_origin = levels_origin;
            layout.staged =
                traffic == PassTraffic::WholeTarget && matches!(job.dst, ResultTexture::Page(_));
            // A staged job's place holds its result, so stays within the device's edge; any other
            // job's only its region, as a larger scratch costs a device whose passes move their
            // whole target.
            let place = if layout.staged {
                job.dst_rect().size
            } else {
                job.region.size
            };
            let size = place.as_u16vec2();
            let origin = scratch.allocate(size).unwrap_or_else(|| {
                round += 1;
                scratch.clear();
                scratch
                    .allocate(size)
                    .expect("a region lies on its surface, which the device's edge holds")
            });
            layout.scratch_round = round;
            layout.scratch_origin = origin.as_uvec2();
            let end = layout.scratch_origin + place;
            needs.scratch = needs.scratch.max(end);
            if layout.staged {
                needs.staging = needs.staging.max(end);
            }
        }
        needs
    }
}

/// What a frame's jobs read as level 0: a capture of the target's pixels, or the target itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LevelZeroFrom {
    Capture,
    Target,
}

/// A prepared job and where [`BlurLayout::lay_out`] laid it out.
#[derive(Clone, Copy, Debug)]
pub(super) struct LaidJob {
    pub(super) job: BlurJob,
    pub(super) layout: JobLayout,
}

/// Where [`BlurLayout::lay_out`] lays a job out: its parameters, the capture and levels origins
/// its batch shares, and its place in the scratch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct JobLayout {
    /// The first of its parameter slots, which lie one after another over the jobs: a tent a
    /// level, then the two axes of the residual. Counted here, as a sum over plans needs no device.
    /// Refused: a vector beside the jobs, written as the parameters are, which must keep the same
    /// order.
    pub(super) first_slot: usize,
    pub(super) capture_origin: UVec2,
    /// The level-1 texel the levels' first texel holds: a multiple of `2^(deepest − 1)` of the
    /// batch's deepest level, so each mip's first texel holds a whole texel of its level.
    pub(super) levels_origin: UVec2,
    /// The round of its batch's residual the job runs in. Each round packs the scratch from empty,
    /// so a batch that overflows one scratch takes more rounds, never a larger scratch.
    pub(super) scratch_round: u32,
    /// Where the residual's first axis writes the region's first texel in the scratch, apart from
    /// every job of its round, in a place as large as its region, or a staged job's
    /// [`BlurJob::dst_rect`] (its second axis takes it in the staging target).
    pub(super) scratch_origin: UVec2,
    /// Whether the job's second axis draws into the staging target, copied onto its page after:
    /// a result on a page, on a device whose passes move their whole target.
    pub(super) staged: bool,
}

impl JobLayout {
    pub(super) const fn origin(self, level: u8) -> UVec2 {
        match level {
            0 => self.capture_origin,
            k => UVec2::new(
                self.levels_origin.x >> (k - 1),
                self.levels_origin.y >> (k - 1),
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct LevelsExtent {
    pub(super) first: UVec2,
    pub(super) mips: u8,
}

impl Extent for LevelsExtent {
    const NONE: Self = Self {
        first: UVec2::ZERO,
        mips: 0,
    };

    fn union(self, other: Self) -> Self {
        Self {
            first: self.first.max(other.first),
            mips: self.mips.max(other.mips),
        }
    }

    fn holds(self, want: Self) -> bool {
        self.first.holds(want.first) && self.mips >= want.mips
    }

    fn grown(self, want: Self, ceiling: u32) -> Self {
        let mips = self.mips.max(want.mips);
        Self {
            first: levels_size(self.first, want.first, mips, ceiling),
            mips,
        }
    }
}

/// What a frame's batches read of the textures they share, each at its largest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct BlurNeeds {
    pub(super) capture: Option<(TargetFormat, UVec2)>,
    pub(super) levels: LevelsExtent,
    pub(super) scratch: UVec2,
    /// The staging target's: the scratch's where a job is staged, else none.
    pub(super) staging: UVec2,
}

impl BlurNeeds {
    fn max(self, other: Self) -> Self {
        let capture = match (self.capture, other.capture) {
            (Some((format, a)), Some((other_format, b))) => {
                debug_assert_eq!(format, other_format, "a frame's captures share its format");
                Some((format, a.max(b)))
            }
            (a, b) => a.or(b),
        };
        Self {
            capture,
            levels: self.levels.union(other.levels),
            scratch: self.scratch.max(other.scratch),
            staging: self.staging.max(other.staging),
        }
    }
}

pub(super) const fn level_extent(surface: UVec2, level: u8) -> UVec2 {
    let lattice = 1u32 << level;
    UVec2::new(surface.x.div_ceil(lattice), surface.y.div_ceil(lattice))
}

pub(super) fn level_region(region: URect, levels: u8, level: u8, surface: UVec2) -> URect {
    let up = u32::from(levels - level);
    URect::from_min_max(region.min << up, region.max() << up).clamp_to(URect::from_min_max(
        UVec2::ZERO,
        level_extent(surface, level),
    ))
}

/// The first mip of levels that hold `have` and must hold `want` texels of level 1 across `mips`
/// levels: [`Extent::grown`], each edge a whole number of the last mip's texels, as a mip floors
/// its halving where a level's extent rounds up.
fn levels_size(have: UVec2, want: UVec2, mips: u8, ceiling: u32) -> UVec2 {
    let last = 1 << (mips - 1);
    have.grown(want, ceiling)
        .map(|side| side.next_multiple_of(last))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cascade::blur_plan::BlurPlan;
    use crate::gpu::atlas::atlas_format::AtlasFormat;
    use crate::gpu::atlas::scratch_cache::ScratchId;

    fn job(plan: BlurPlan, surface: UVec2, region: URect, dst: ResultTexture) -> BlurJob {
        BlurJob {
            plan,
            surface,
            format: TargetFormat::RGBA8_SRGB,
            footprint: region,
            region,
            dst,
            dst_origin: UVec2::ZERO,
        }
    }

    /// Two jobs of 97 × 64 texels fit a scratch of 128 only one below the other, and one of 97 a
    /// round each, at its origin. Each reads the whole surface as level 0 and no level past it, and
    /// takes the 0 + 2 slots of its residual. A target read in place needs no capture.
    #[test]
    fn a_batch_past_the_scratch_takes_another_round() {
        let surface = UVec2::new(97, 64);
        let whole = job(
            BlurPlan::new(1.5),
            surface,
            URect::new(0, 0, 97, 64),
            ResultTexture::Page(0),
        );
        assert_eq!(whole.plan.levels(), 0);
        for (edge, zero, second, scratch) in [
            (128, LevelZeroFrom::Capture, (0, 64), UVec2::new(97, 128)),
            (97, LevelZeroFrom::Capture, (1, 0), surface),
            (97, LevelZeroFrom::Target, (1, 0), surface),
        ] {
            let mut layout = BlurLayout::within(edge, PassTraffic::Drawn);
            #[expect(
                clippy::single_range_in_vec_init,
                reason = "one batch of both jobs, not the jobs' indices"
            )]
            let needs = layout.lay_out(&[whole; 2], [0..2].into_iter(), zero);
            let capture = match zero {
                LevelZeroFrom::Capture => Some((TargetFormat::RGBA8_SRGB, surface)),
                LevelZeroFrom::Target => None,
            };
            assert_eq!(
                needs,
                BlurNeeds {
                    capture,
                    levels: LevelsExtent::NONE,
                    scratch,
                    staging: UVec2::ZERO,
                },
                "{edge} {zero:?}"
            );
            let places: Vec<JobLayout> = layout.jobs().iter().map(|laid| laid.layout).collect();
            let second = JobLayout {
                first_slot: 2,
                scratch_round: second.0,
                scratch_origin: UVec2::new(0, second.1),
                ..JobLayout::default()
            };
            assert_eq!(places, [JobLayout::default(), second], "{edge} {zero:?}");
        }
    }

    /// Regions from (14, 9) of a 1-level job, already in level 1, and from (5, 1) of a 3-level one,
    /// (20, 4) of level 1: the levels start at (14, 4), floored to a multiple of `2^(3 − 1)`, and
    /// hold up to the deep region's end, (5 + 20) · 4 = 100 by (1 + 20) · 4 = 84, less the origin.
    /// In batches apart each starts at its own, and the needs are the larger of each axis. A
    /// staged job's place holds its result, an apron of 2 a side more, in the scratch and the
    /// staging target alike; a scratch result is never staged.
    #[test]
    fn a_batch_shares_origins_its_deepest_level_divides() {
        let surface = UVec2::new(320, 256);
        let page = ResultTexture::Page(0);
        let scratch = ResultTexture::Scratch(ScratchId {
            format: AtlasFormat::Rgba16F,
            idx: 0,
            generation: 0,
        });
        let jobs = [
            job(
                BlurPlan::new(4.01),
                surface,
                URect::new(14, 9, 27, 26),
                page,
            ),
            job(
                BlurPlan::new(20.0),
                surface,
                URect::new(5, 1, 20, 20),
                scratch,
            ),
        ];
        assert_eq!(jobs.map(|job| job.plan.levels()), [1, 3]);
        assert_eq!(jobs.map(|job| job.plan.apron()), [2, 2]);
        let lay = |batches: &[Range<usize>], traffic| {
            let mut layout = BlurLayout::within(1024, traffic);
            let needs = layout.lay_out(&jobs, batches.iter().cloned(), LevelZeroFrom::Target);
            let laid: Vec<JobLayout> = layout.jobs().iter().map(|laid| laid.layout).collect();
            (needs, laid)
        };
        #[expect(
            clippy::single_range_in_vec_init,
            reason = "one batch of both jobs, not the jobs' indices"
        )]
        let together = [0..2];
        let (needs, laid) = lay(&together, PassTraffic::Drawn);
        assert_eq!(laid[0].levels_origin, UVec2::new(12, 4));
        assert_eq!(laid[1].levels_origin, UVec2::new(12, 4));
        // A tent and two axes, then three tents and two axes.
        assert_eq!([laid[0].first_slot, laid[1].first_slot], [0, 3]);
        assert_eq!(
            needs.levels,
            LevelsExtent {
                first: UVec2::new(88, 80),
                mips: 3
            }
        );
        assert_eq!(needs.staging, UVec2::ZERO);

        let (apart, laid) = lay(&[0..1, 1..2], PassTraffic::Drawn);
        assert_eq!(laid[0].levels_origin, UVec2::new(14, 9));
        assert_eq!(laid[1].levels_origin, UVec2::new(20, 4));
        // (41, 35) − (14, 9) = (27, 26) against (100, 84) − (20, 4) = (80, 80).
        assert_eq!(apart.levels.first, UVec2::new(80, 80));
        assert_eq!(apart.scratch, UVec2::new(27, 26));

        let (staged, laid) = lay(&[0..1, 1..2], PassTraffic::WholeTarget);
        assert_eq!([laid[0].staged, laid[1].staged], [true, false]);
        assert_eq!(staged.scratch, UVec2::new(31, 30));
        assert_eq!(staged.staging, UVec2::new(31, 30));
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
}
