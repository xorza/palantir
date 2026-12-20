//! Schedule-walk benchmark: CPU cost of turning one `RenderBuffer` into the ordered `RenderStep`
//! stream, over frames of many groups, each a scope of one scissor.
//!
//! The walk emits `SetScissor` only where the requested rect differs from the one set. Each
//! workload isolates one shape of that:
//!
//! - `distinct_scissors`: every group has its own rect, so nothing can be elided.
//! - `shared_scissor`: every group has the same rect.
//! - `quads_then_image`: each group re-requests the scissor it already holds.
//! - `text_then_image`: a wider text batch really moves the rect, so every request is a genuine
//!   transition and the stream must not shrink.
//!
//! `segments/<backdrops>/512` walks a 512-run frame in `backdrops + 1` pieces broken at barriers
//! spread evenly through it: the CPU the breaks add over one walk.
//!
//! Walks run at full repaint (`damage = None`), as the damage opener's two fixed steps would only
//! dilute the per-group signal. Wall time is the decision metric; step and scissor counts print
//! once per workload.

use crate::bench::backends::Backend;
use crate::bench::kind::{Kind, Scale};
use crate::common::span::Span;
use crate::display::Display;
use crate::gpu::frame::schedule::RunSpan;
use crate::gpu::frame::schedule::internals::WalkCounts;
use crate::primitives::geometry::urect::URect;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_buffer::draw_run::{DrawRun, Lane};
use crate::renderer::render_buffer::fill_form::FillForm;
use crate::renderer::render_buffer::paint_tier::PaintTier;
use crate::renderer::render_buffer::quad_draw_row::{QuadDrawRow, QuadInstance, QuadKey};
use criterion::{Criterion, Throughput};
use glam::UVec2;
use std::hint::black_box;

const VIEWPORT: u32 = 1024;
const SEGMENT_GROUPS: usize = 512;

#[derive(Clone, Copy, Debug)]
enum Workload {
    DistinctScissors,
    SharedScissor,
    QuadsThenImage,
    TextThenImage,
}

impl Workload {
    const ALL: [Self; 4] = [
        Self::DistinctScissors,
        Self::SharedScissor,
        Self::QuadsThenImage,
        Self::TextThenImage,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::DistinctScissors => "distinct_scissors",
            Self::SharedScissor => "shared_scissor",
            Self::QuadsThenImage => "quads_then_image",
            Self::TextThenImage => "text_then_image",
        }
    }

    /// One rect per group: distinct variants walk down the viewport in 8px bands, shared ones
    /// hand every group the same band.
    const fn scissor(self, group: usize) -> URect {
        match self {
            Self::DistinctScissors | Self::QuadsThenImage | Self::TextThenImage => {
                URect::new(0, (group as u32 * 8) % (VIEWPORT - 8), VIEWPORT, 8)
            }
            Self::SharedScissor => URect::new(0, 0, VIEWPORT, 8),
        }
    }

    /// The scissor requests a walk over `groups` groups emits: one per group, one in all where
    /// they share it, or three per group with a wider text batch between quads and image.
    const fn scissors(self, groups: usize) -> usize {
        match self {
            Self::DistinctScissors | Self::QuadsThenImage => groups,
            Self::SharedScissor => 1,
            Self::TextThenImage => 3 * groups,
        }
    }

    fn fixture(self, groups: usize) -> RenderBuffer {
        assert!(groups > 0);
        let mut buffer = RenderBuffer::new();
        buffer.display = Display::from_physical(UVec2::splat(VIEWPORT), 1.0);
        for _ in 0..groups {
            buffer.quads.push(QuadDrawRow {
                key: QuadKey::Fill(FillForm::BOX_SOLID),
                scissor: None,
                instance: QuadInstance::default(),
            });
        }
        for group in 0..groups {
            let scissor = Some(self.scissor(group));
            let at = Span::new(group as u32, 1);
            let run = |lane, scissor: Option<URect>| DrawRun {
                lane,
                rows: at,
                scissor,
                bounds: scissor.unwrap_or(URect::new(0, 0, VIEWPORT, VIEWPORT)),
                batch: group as u32,
            };
            buffer.runs.push(run(Lane::Quad, scissor));
            if matches!(self, Self::TextThenImage) {
                // Wider than the group's band, as a text batch's bounds exceed a clipped owner's.
                let wide = Some(URect::new(0, 0, VIEWPORT, VIEWPORT));
                buffer.runs.push(run(Lane::Text, wide));
            }
            match self {
                Self::QuadsThenImage | Self::TextThenImage => {
                    buffer.runs.push(run(Lane::Tier(PaintTier::Image), scissor));
                }
                Self::DistinctScissors | Self::SharedScissor => {}
            }
        }
        buffer
    }
}

/// `atomic/schedule/cpu/walk/<workload>/<groups>`: one render buffer into its step stream, per
/// group.
pub(crate) fn atomic(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "schedule", Scale::Sample);
    for workload in Workload::ALL {
        for groups in [64, 512] {
            group.throughput(Throughput::Elements(groups as u64));
            let case = format!("walk/{}/{groups}", workload.label());
            group.bench_function(Backend::Cpu.case(&case), |b| {
                let buffer = workload.fixture(groups);
                let counts = WalkCounts::of(&buffer, None, RunSpan::ALL);
                assert_eq!(counts.scissors, workload.scissors(groups), "{case}");
                b.iter(|| black_box(WalkCounts::of(&buffer, None, RunSpan::ALL)));
            });
        }
    }
    for backdrops in [1u32, 8, 64] {
        group.throughput(Throughput::Elements(SEGMENT_GROUPS as u64));
        group.bench_function(
            Backend::Cpu.case(&format!("segments/{backdrops}/{SEGMENT_GROUPS}")),
            |b| {
                let buffer = Workload::DistinctScissors.fixture(SEGMENT_GROUPS);
                let barriers: Vec<u32> = (1..=backdrops)
                    .map(|i| i * SEGMENT_GROUPS as u32 / (backdrops + 1))
                    .collect();
                let walk_all = || {
                    let mut from = 0;
                    let mut scissors = 0;
                    for barrier in barriers.iter().copied().map(Some).chain([None]) {
                        scissors +=
                            WalkCounts::of(&buffer, None, RunSpan { from, barrier }).scissors;
                        from = barrier.unwrap_or(from);
                    }
                    scissors
                };
                // Every group sets its own scissor once, whichever piece walks it.
                assert_eq!(
                    walk_all(),
                    SEGMENT_GROUPS,
                    "segments/{backdrops}/{SEGMENT_GROUPS}"
                );
                b.iter(|| black_box(walk_all()));
            },
        );
    }
    group.finish();
}
