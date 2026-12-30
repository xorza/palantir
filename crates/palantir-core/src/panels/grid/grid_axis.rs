//! [`GridAxis`]: one axis of one grid as the track solve reads it, and every predicate over its
//! tracks.

use crate::common::span::Span;
use crate::panels::axis_share;
use crate::panels::fill_item::{FillDemand, FillItem};
use crate::panels::hug_item::HugItem;
use crate::primitives::layout::track::Track;
use crate::primitives::math::num::F32Px;

/// One grid axis as the solve reads it: its tracks, and the gap between them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GridAxis<'a> {
    pub(crate) tracks: &'a [Track],
    pub(crate) gap: f32,
}

/// What each track of an axis holds at its least and at its most. A struct, as two adjacent
/// `&[f32]` parameters swap silently.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TrackRanges<'a> {
    pub(crate) least: &'a [f32],
    pub(crate) most: &'a [f32],
}

/// [`TrackRanges`] as a measure fills them.
#[derive(Debug)]
pub(crate) struct TrackRangesMut<'a> {
    pub(crate) least: &'a mut [f32],
    pub(crate) most: &'a mut [f32],
}

impl TrackRangesMut<'_> {
    pub(crate) const fn read(&self) -> TrackRanges<'_> {
        TrackRanges {
            least: self.least,
            most: self.most,
        }
    }
}

/// The lists a line of tracks is shared through, kept for their capacity.
#[derive(Debug, Default)]
pub(crate) struct TrackShares {
    /// The tracks that give way: the Hug ones, and the Fixed ones that [yield](Track::yields).
    hugs: Vec<HugItem<usize>>,
    pub(crate) fills: Vec<FillItem<usize>>,
}

impl GridAxis<'_> {
    /// Start each track at what it holds with no cell, its `min` and its [`Track::bare_max`], as
    /// CSS Grid starts each base size at the track's minimum (§12.4). Cells raise them, and a
    /// spanning cell grows the tracks it crosses by what they leave short
    /// ([`Self::distribute_span`]).
    pub(crate) fn seed(self, ranges: &mut TrackRangesMut<'_>) {
        let TrackRangesMut { least, most } = ranges;
        for ((t, least), most) in self.tracks.iter().zip(&mut **least).zip(&mut **most) {
            *least = t.min();
            *most = t.bare_max();
        }
    }

    /// Raise track `i` of `extents` to hold `need`, no further than its `max`. A Fixed track holds
    /// its own size whatever it is given.
    ///
    /// The one fold of a cell into its track, for measure and intrinsic alike: a cell a capped
    /// track cannot hold leaves its rest to the tracks a span crosses with it.
    pub(crate) const fn raise(self, i: usize, need: f32, extents: &mut [f32]) {
        let track = &self.tracks[i];
        if track.sizing().fixed_value().is_none() {
            extents[i] = extents[i].max(track.content_floor(need));
        }
    }

    /// Raise each track's most to its least, as spans can grow the least of a track further.
    pub(crate) fn settle(min: &[f32], max: &mut [f32]) {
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
    pub(crate) fn fill_extent(self, extents: &[f32]) -> f32 {
        let weights: f32 = self
            .tracks
            .iter()
            .filter_map(|t| t.sizing().fill_weight())
            .sum();
        self.fill_fraction(extents) * weights
    }

    /// The sum of `sizes` over the tracks that do not Fill.
    pub(crate) fn sum_non_fill(self, sizes: &[f32]) -> f32 {
        self.sum_of(sizes, |t| t.sizing().fill_weight().is_none())
    }

    /// The sum of `sizes` over the tracks that Fill.
    pub(crate) fn sum_fill(self, sizes: &[f32]) -> f32 {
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
    pub(crate) fn floor(self, content_min: &[f32], sizes: &[f32]) -> f32 {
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
    pub(crate) fn crosses_fill(self, span: Span) -> bool {
        any_fill(&self.tracks[span.range()])
    }

    /// Whether a track of the axis Fills.
    pub(crate) fn has_fill(self) -> bool {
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
    /// makes another column, and by the shared fraction the grid, wider. Refused too: CSS's
    /// fraction for weights that sum under 1, which leaves a part unshared; a weight is a WPF star
    /// ratio here, as where the tracks resolve.
    pub(crate) fn distribute_span(
        self,
        span: Span,
        need: f32,
        extents: &mut [f32],
        fills: &mut Vec<FillItem<usize>>,
    ) {
        let Self { tracks, gap } = self;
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

    /// The gaps between the tracks.
    pub(crate) fn gaps(self) -> f32 {
        self.gap.gaps_between(self.tracks.len())
    }

    /// Whether a track is sized by its cells ahead of their measure: not one that is Fixed.
    pub(crate) fn reads_content(self) -> bool {
        let fixed = |t: &Track| t.sizing().fixed_value().is_some();
        !self.tracks.iter().all(fixed)
    }

    /// Whether a track gives way in a line too short, so that the room the axis has counts.
    pub(crate) fn gives_way(self) -> bool {
        self.tracks
            .iter()
            .any(|t| t.sizing().is_hug() || t.yields())
    }

    /// The least line in which no track gives way: each at its most, but a Fill track at its
    /// floor.
    pub(crate) fn wants(self, ranges: TrackRanges<'_>) -> f32 {
        let TrackRanges { least, most } = ranges;
        self.tracks
            .iter()
            .zip(least)
            .zip(most)
            .map(|((t, &least), &most)| {
                if t.sizing().fill_weight().is_some() {
                    t.content_floor(least)
                } else {
                    t.fixed_size().unwrap_or_else(|| hug_most(t, least, most))
                }
            })
            .sum::<f32>()
            + self.gaps()
    }

    /// The most the Fill tracks take together.
    pub(crate) fn fill_cap(self) -> f32 {
        self.tracks
            .iter()
            .filter(|t| t.sizing().fill_weight().is_some())
            .map(|t| t.max())
            .sum()
    }

    /// Sizes each track in a line of `total`:
    ///
    /// 1. **Fixed:** its size within its clamps; one that [yields](Track::yields) takes part as a
    ///    Hug track, whose least is its `min` and whose most its size.
    /// 2. **Hug:** each at its most where the line has room for that beside the Fill tracks'
    ///    floors, each at its least where it has none for that, else its least and a part of the
    ///    rest, in proportion to what it can give. As in CSS Grid a Hug track never squeezes a Fill
    ///    one below its content.
    /// 3. **Fill:** the rest by weight ([`FillItem::distribute`]), each within its floor and its
    ///    `max`.
    pub(crate) fn solve(
        self,
        ranges: TrackRanges<'_>,
        total: f32,
        sizes: &mut Vec<f32>,
        shares: &mut TrackShares,
    ) {
        let TrackShares { hugs, fills } = shares;
        hugs.clear();
        fills.clear();
        sizes.clear();
        let mut taken = self.gaps();
        for (i, t) in self.tracks.iter().enumerate() {
            let (least, most) = (ranges.least[i], ranges.most[i]);
            let mut size = 0.0;
            if let Some(weight) = t.sizing().fill_weight() {
                let demand = FillDemand {
                    weight,
                    floor: t.content_floor(least),
                    cap: t.max(),
                };
                fills.push(FillItem::new(i, demand));
            } else if t.sizing().is_hug() {
                hugs.push(HugItem::new(
                    i,
                    t.content_floor(least),
                    hug_most(t, least, most),
                ));
            } else if let Some(fixed) = t.fixed_size() {
                if t.yields() {
                    hugs.push(HugItem::new(i, t.min(), fixed));
                } else {
                    size = fixed;
                    taken += fixed;
                }
            }
            sizes.push(size);
        }
        axis_share::solve(hugs, fills, total - taken);
        for item in hugs.iter() {
            sizes[item.key] = item.size;
        }
        for item in fills.iter() {
            sizes[item.key] = item.size;
        }
    }

    /// The size of each track known before its cells are measured, and no bound for any other, so
    /// a cell in one measures to what it wants: a Fixed track that does not
    /// [yield](Track::yields) alone has one.
    pub(crate) fn known_sizes(self, sizes: &mut Vec<f32>) {
        sizes.clear();
        sizes.extend(self.tracks.iter().map(|t| {
            t.fixed_size()
                .filter(|_| !t.yields())
                .unwrap_or(f32::INFINITY)
        }));
    }

    /// The tracks `span` crosses at `sizes`, and the gaps between them.
    #[inline]
    pub(crate) fn span_size(self, span: Span, sizes: &[f32]) -> f32 {
        match &sizes[span.range()] {
            [size] => *size,
            sizes => sizes.iter().sum::<f32>() + self.gap.gaps_between(sizes.len()),
        }
    }

    /// Where each track starts, from the start of the axis.
    pub(crate) fn offsets(self, sizes: &[f32], offsets: &mut Vec<f32>) {
        offsets.clear();
        let mut at = 0.0;
        for &size in sizes {
            offsets.push(at);
            at += size + self.gap;
        }
    }

    /// Set what each track that does not Fill holds to its size, and raise a Fill track to its
    /// `min`, for the spans to grow from.
    pub(crate) fn hold(self, sizes: &[f32], extents: &mut [f32]) {
        for ((t, &size), extent) in self.tracks.iter().zip(sizes).zip(extents) {
            *extent = if t.sizing().fill_weight().is_none() {
                size
            } else {
                extent.max(t.min())
            };
        }
    }
}

/// The most a Hug track takes, no less than its least.
const fn hug_most(track: &Track, least: f32, most: f32) -> f32 {
    most.max(track.content_floor(least)).min(track.max())
}

fn any_fill(tracks: &[Track]) -> bool {
    tracks.iter().any(|t| t.sizing().fill_weight().is_some())
}
