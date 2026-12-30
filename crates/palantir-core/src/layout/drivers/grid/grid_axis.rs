//! [`GridAxis`]: one axis of one grid as the track solve reads it, and every predicate over its tracks.

use crate::common::span::Span;
use crate::layout::drivers::grid::grid_track_store::{GridAxisId, GridTrackStore};
use crate::panels::fill_item::{FillDemand, FillItem};
use crate::primitives::layout::offer;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::layout::track::Track;
use crate::primitives::math::num::F32Px;

/// One grid axis as the solve reads it: which grid and axis, its tracks, and the gap between them.
#[derive(Clone, Copy, Debug)]
pub(super) struct GridAxis<'a> {
    pub(super) id: GridAxisId,
    pub(super) tracks: &'a [Track],
    pub(super) gap: f32,
}

/// What an axis's Fill tracks add to the grid's measured size, and the least offer it holds from.
#[derive(Clone, Copy, Debug)]
pub(super) struct FillShare {
    /// What holds each track's measured extent at a shared fraction ([`GridAxis::fill_extent`]),
    /// as CSS Grid §12.7.1 sizes a flexible track in indefinite space and WPF's Grid sums a star
    /// track's `MinSize`. Where the grid fills a finite offer, at most what the tracks resolved
    /// to at it: a min-clamped track would raise the shared fraction past the offer.
    pub(super) extent: f32,
    /// The axis's [`ContentMeasure::stable_from`](crate::layout::node_measure::ContentMeasure::stable_from), the tracks' own and the cap's.
    pub(super) stable_from: f32,
}

impl GridAxis<'_> {
    /// Raise track `i` of `extents` to hold `need`, no further than its `max`. A Fixed track holds
    /// its own size whatever it is given.
    ///
    /// The one fold of a cell into its track, for measure and intrinsic alike: a cell a capped
    /// track cannot hold leaves its rest to the tracks a span crosses with it.
    pub(super) const fn raise(self, i: usize, need: f32, extents: &mut [f32]) {
        let track = &self.tracks[i];
        if track.sizing().fixed_value().is_none() {
            extents[i] = extents[i].max(track.content_floor(need));
        }
    }

    /// Raise each track's most to its least, as spans can grow the least of a track further.
    pub(super) fn settle(min: &[f32], max: &mut [f32]) {
        for (max, &min) in max.iter_mut().zip(min) {
            *max = max.max(min);
        }
    }

    /// The flexible fraction the Fill tracks need to hold their `extents`, each at least its
    /// track's `min`, as CSS Grid finds an `fr` for indefinite free space (§12.7.1): the largest
    /// extent over its track's weight. `0` with no Fill track.
    fn fill_fraction(self, extents: &[f32]) -> f32 {
        self.tracks
            .iter()
            .zip(extents)
            .filter_map(|(t, &extent)| Some(extent.max(t.min()) / t.sizing().fill_weight()?))
            .fold(0.0, f32::max)
    }

    /// What the Fill tracks take at the [`Self::fill_fraction`] of `extents`: the fraction times
    /// their summed weight.
    pub(super) fn fill_extent(self, extents: &[f32]) -> f32 {
        let weights: f32 = self
            .tracks
            .iter()
            .filter_map(|t| t.sizing().fill_weight())
            .sum();
        self.fill_fraction(extents) * weights
    }

    /// The sum of `sizes` over the tracks that do not Fill.
    pub(super) fn sum_non_fill(self, sizes: &[f32]) -> f32 {
        self.sum_of(sizes, |t| t.sizing().fill_weight().is_none())
    }

    /// The sum of `sizes` over the tracks that Fill.
    fn sum_fill(self, sizes: &[f32]) -> f32 {
        self.sum_of(sizes, |t| t.sizing().fill_weight().is_some())
    }

    fn sum_of(self, sizes: &[f32], keep: impl Fn(&Track) -> bool) -> f32 {
        self.tracks
            .iter()
            .zip(sizes)
            .filter(|(t, _)| keep(t))
            .map(|(_, &size)| size)
            .sum()
    }

    /// The sum of the tracks at their least, `content_min` their min-content floors: a Fill track
    /// holds its content as a Hug one does, as CSS Grid's `1fr` has an automatic minimum
    /// ([fr](https://www.w3.org/TR/css-grid-1/#fr-unit)).
    pub(super) fn floor(self, content_min: &[f32], sizes: &[f32]) -> f32 {
        self.tracks
            .iter()
            .zip(content_min)
            .zip(sizes)
            .map(|((t, &min), &size)| {
                if t.sizing().fixed_value().is_some() {
                    // Its `min`, below its size when it yields.
                    t.min().min(size)
                } else {
                    t.content_floor(min)
                }
            })
            .sum()
    }

    /// Whether `span` crosses a Fill track: such a span grows only its Fill tracks
    /// ([`Self::distribute_span`]), after every span that crosses none (CSS Grid §12.5 steps 3, 4).
    pub(super) fn crosses_fill(self, span: Span) -> bool {
        any_fill(&self.tracks[span.range()])
    }

    /// Whether a track of the axis Fills.
    pub(super) fn has_fill(self) -> bool {
        any_fill(self.tracks)
    }

    /// Grow the tracks `span` crosses until the span holds `need` (CSS Grid §12.5 steps 3 and 4). A
    /// span that crosses a Fill track grows only its Fill tracks and holds every other track at its
    /// extent (step 4); one that crosses none grows its Hug tracks evenly by the shortfall (step
    /// 3). A track that reaches its `max` stops there and the rest goes to the others; what no
    /// track can take overflows. `extents` holds every crossed track's, a Fixed track's included:
    /// its `min` for a span's least, its size for its most, its resolved size once the line is
    /// solved. `fills` is scratch.
    ///
    /// The Fill tracks share what the others leave at one fraction, each at least its extent, as
    /// CSS Grid finds the `fr` a spanning item needs (§12.7.1), so the grid's own fraction
    /// ([`Self::fill_fraction`]) is no larger than its cells ask for. Refused: the shortfall split
    /// by weight on top of the extents, as step 4 reads, with which a narrower cell in one column
    /// makes another column, and by the shared fraction the grid, wider. Refused too: CSS's fraction
    /// for weights that sum under 1, which leaves a part unshared; a weight is a WPF star ratio
    /// here, as where the tracks resolve.
    pub(super) fn distribute_span(
        self,
        span: Span,
        need: f32,
        extents: &mut [f32],
        fills: &mut Vec<FillItem<usize>>,
    ) {
        let Self { tracks, gap, .. } = self;
        let range = span.range();
        let crossed = &tracks[range.clone()];
        let extents = &mut extents[range];
        let gaps = gap.gaps_between(crossed.len());
        let mut shortfall = need - (extents.iter().sum::<f32>() + gaps);
        if shortfall <= 0.0 {
            return;
        }
        if any_fill(crossed) {
            fills.clear();
            let mut held = gaps;
            for (i, (t, &extent)) in crossed.iter().zip(extents.iter()).enumerate() {
                match t.sizing().fill_weight() {
                    Some(weight) => fills.push(FillItem::new(
                        i,
                        FillDemand {
                            weight,
                            floor: extent,
                            cap: t.max(),
                        },
                    )),
                    None => held += extent,
                }
            }
            FillItem::distribute(fills, need - held);
            for item in fills.iter() {
                extents[item.key] = item.size;
            }
            return;
        }
        let grows = |t: &Track, extent: f32| t.sizing().is_hug() && extent < t.max();
        // Each round fills every open track or closes at least one, so one round per track and a
        // last one suffice. Bounded, not `while`: a share too small to move a large extent in f32
        // would leave the shortfall where it was.
        for _ in 0..=crossed.len() {
            let open = crossed
                .iter()
                .zip(extents.iter())
                .filter(|(t, extent)| grows(t, **extent))
                .count();
            if open == 0 || shortfall <= 0.0 {
                return;
            }
            let share = shortfall / open as f32;
            for (t, extent) in crossed.iter().zip(extents.iter_mut()) {
                if grows(t, *extent) {
                    let grown = (*extent + share).min(t.max());
                    shortfall -= grown - *extent;
                    *extent = grown;
                }
            }
        }
    }

    /// The share of this axis's tracks, resolved in `store`, on a grid sized `sizing` offered
    /// `avail`.
    pub(super) fn fill_share(
        self,
        sizing: Sizing,
        avail: f32,
        store: &GridTrackStore,
    ) -> FillShare {
        let id = self.id;
        let held = self.fill_extent(store.extents(id));
        let stable_from = store.stable_from(id);
        if sizing.is_hug() || !self.has_fill() {
            return FillShare {
                extent: held,
                stable_from,
            };
        }
        if avail.is_infinite() {
            // Nothing capped the hold here, and a finite offer may.
            return FillShare {
                extent: held,
                stable_from: offer::AT_OFFER_ONLY,
            };
        }
        let resolved = self.sum_fill(store.sizes(id));
        if held <= resolved {
            // A larger offer gives the Fill tracks no less, so the hold stands from this offer
            // up; a smaller one may cap it.
            FillShare {
                extent: held,
                stable_from: stable_from.max(avail),
            }
        } else {
            FillShare {
                extent: resolved,
                stable_from: offer::AT_OFFER_ONLY,
            }
        }
    }
}

fn any_fill(tracks: &[Track]) -> bool {
    tracks.iter().any(|t| t.sizing().fill_weight().is_some())
}
