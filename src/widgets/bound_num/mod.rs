//! The numeric target a value widget writes through.

use crate::primitives::math::libm_ext::Libm;
use crate::primitives::text::interned_str::InternedStr;
use crate::ui::Ui;
use crate::widgets::axis_keys::{AxisEnd, Travel};
use std::num::IntErrorKind;
use std::ops::RangeInclusive;

/// The numeric target a value widget writes through: an `f32`, `f64`, `i32` or `i64`, borrowed
/// mutably, so a caller binds its own field with no cast. Built through `From`, e.g.
/// `DragValue::new(&mut my_i64)`. A closed set of the crate's scalars, as egui's `Numeric`
/// trait covers its own. Opaque, so `From` is the one way in.
#[derive(Debug)]
pub struct BoundNum<'a>(Repr<'a>);

/// The four targets a [`BoundNum`] binds.
#[derive(Debug)]
enum Repr<'a> {
    I32(&'a mut i32),
    I64(&'a mut i64),
    /// A 32-bit float target, the crate's own scalar: a value snaps to its decimals in `f64`,
    /// then rounds to the nearest `f32`. A NaN or infinite value shows as it is, as an `F64`'s.
    F32(&'a mut f32),
    /// A 64-bit float target. A NaN or infinite value shows as it is, and a scrub or a key moves
    /// it from `0.0`, so the first write lands on a number inside the bounds.
    F64(&'a mut f64),
}

/// How keys move a bound number: a step's size, a page's, and the ends Home and End go to, where
/// an infinite end takes no key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TravelRule {
    pub(crate) step: f64,
    pub(crate) page: f64,
    pub(crate) min: f64,
    pub(crate) max: f64,
}

/// A value read out of a [`BoundNum`] at its stored precision: the owned anchor a
/// gesture holds across frames. An integer stays an `i64` because widening past 2^53
/// would store a rounded number over the exact one; an `f32` widens to `f64` exactly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Num {
    I64(i64),
    F64(f64),
}

impl Num {
    /// Whether `other` is this value bit for bit, so a float's `-0.0` and `0.0` differ.
    pub(crate) const fn same_bits(self, other: Self) -> bool {
        match (self, other) {
            (Self::I64(a), Self::I64(b)) => a == b,
            (Self::F64(a), Self::F64(b)) => a.to_bits() == b.to_bits(),
            (Self::I64(_), Self::F64(_)) | (Self::F64(_), Self::I64(_)) => false,
        }
    }

    /// This value where a gesture may start from it. A non-finite float is `0.0`, the neutral, so a
    /// scrub or a step from it lands on a number inside the bounds; a NaN anchor in an unbounded
    /// range would clamp to `-inf`.
    const fn anchor(self) -> Self {
        match self {
            Self::F64(v) if !v.is_finite() => Self::F64(0.0),
            num => num,
        }
    }

    /// This value as an `f64` for visual quantities; lossy past 2^53, so an integer is written
    /// back through it only on a step grid that holds fractions.
    pub(crate) const fn widen(self) -> f64 {
        match self {
            Self::I64(v) => v as f64,
            Self::F64(v) => v,
        }
    }
}

/// How far along `min..=max` `value` sits, 0 at `min`, which may be above `max`. Division and clamp
/// stay in `f64`, as narrowing first would pin whole classes of ranges to one end; a range whose
/// ends meet or do not end covers none of it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a share in [0, 1], which an f32 holds to well under a pixel of any widget"
)]
pub(crate) fn share_of(value: f64, min: f64, max: f64) -> f32 {
    let share = (value - min) / (max - min);
    if share.is_finite() {
        share.clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// How a value widget stores a number: snapped to the step grid if one is set, clamped into
/// `lo..=hi`, a float target rounded to `decimals` fractional digits.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StoreRule {
    lo: f64,
    hi: f64,
    decimals: usize,
    /// Where the step grid starts: the widget's `min`, or zero while `min` is unbounded.
    anchor: f64,
    step: Option<f64>,
}

impl StoreRule {
    /// The rule for a widget bounded by `min` and `max` in either order. Ordered with float
    /// `min`/`max`, which return the other operand for a NaN bound, so a degenerate pair still
    /// clamps to a number.
    pub(crate) const fn new(min: f64, max: f64, decimals: usize) -> Self {
        debug_assert!(
            decimals <= MAX_DECIMALS,
            "decimals is coerced at the setter"
        );
        Self {
            lo: min.min(max),
            hi: min.max(max),
            decimals,
            anchor: if min.is_finite() { min } else { 0.0 },
            step: None,
        }
    }

    /// The rule with every stored value on the grid of `step` from `min`, the widget's
    /// [`step`](crate::Slider::step); `None` keeps the values continuous.
    pub(crate) const fn step(mut self, step: Option<f64>) -> Self {
        self.step = step;
        self
    }

    /// `value` on the grid point nearest it inside the bounds, so a span that is no multiple of
    /// the step ends on its last grid value (`0..=10` by 4 takes 10 to 8); no grid passes the
    /// value through. The point is rounded to the digits the step and the anchor hold, so the
    /// third step of 0.1 is 0.3, not `3.0 * 0.1`, as Blink's `StepRange` steps in decimal.
    fn snapped(self, value: f64) -> f64 {
        let Some(step) = self.step else {
            return value;
        };
        let first = self.steps_to(self.lo, step, f64::ceil);
        let last = self.steps_to(self.hi, step, f64::floor);
        let k = ((value - self.anchor) / step).round().clamp(first, last);
        let digits = decimal_digits(step).max(decimal_digits(self.anchor));
        round_to_decimals(self.anchor + k * step, digits)
    }

    /// [`Self::snapped`] for an integer: the grid point nearest `whole + part`, exact where an
    /// `f64` is not, that `range`, the target's own, holds. `None` with no grid, or with one that
    /// holds fractions.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the step and the anchor are whole and inside the `i64` range, and a step count \
                  past `i128`, as an unbounded side's, saturates"
    )]
    fn snapped_whole(self, whole: i64, part: f64, range: RangeInclusive<i64>) -> Option<i64> {
        let step = self.step?;
        let is_i64 = |v: f64| v.fract() == 0.0 && v.abs() < -(i64::MIN as f64);
        if !is_i64(step) || !is_i64(self.anchor) {
            return None;
        }
        let first = self.steps_to(self.lo, step, f64::ceil) as i128;
        let last = self.steps_to(self.hi, step, f64::floor) as i128;
        let (step, anchor) = (step as i128, self.anchor as i128);
        let first = first.max(-(anchor - i128::from(*range.start())).div_euclid(step));
        let last = last.min((i128::from(*range.end()) - anchor).div_euclid(step));
        let span = i128::from(whole) - anchor;
        let rest = ((span % step) as f64 + part) / step as f64;
        let k = (span / step + rest.round() as i128).max(first).min(last);
        Some((anchor + k * step) as i64)
    }

    /// The whole count of `step`s from the anchor to `bound`, rounded by `inward` unless the
    /// count is whole. A span that is a whole number of steps divides a few ulps off
    /// (`0.3 / 0.1` is `2.9999999999999996`), so a product within the slack of the span is the
    /// whole count. The bound, the anchor, their difference, the step times the count and the
    /// product each round by at most half an ulp, which adds up to
    /// `EPSILON * (0.5 * (|bound| + |anchor|) + 1.5 * |span|)`, under the slack as `|span|` is at
    /// most `|bound| + |anchor|`. An unbounded side counts infinite steps.
    fn steps_to(self, bound: f64, step: f64, inward: fn(f64) -> f64) -> f64 {
        let span = bound - self.anchor;
        let count = span / step;
        let slack = f64::EPSILON * (bound.abs() + self.anchor.abs() + span.abs());
        if (count.round() * step - span).abs() <= slack {
            count.round()
        } else {
            inward(count)
        }
    }

    /// `value` pulled into the bounds, through `max`/`min` rather than `clamp`, which asserts
    /// ordered bounds and trips on NaN.
    const fn clamp(self, value: f64) -> f64 {
        value.max(self.lo).min(self.hi)
    }
}

/// The most fractional digits an `f64` holds; more would print float noise and overflow
/// `10^decimals`. A widget's `decimals` setter coerces to it.
pub(crate) const MAX_DECIMALS: usize = 15;

impl BoundNum<'_> {
    /// The value a gesture moves from; see [`Num::anchor`].
    pub(crate) fn read(&self) -> Num {
        self.stored().anchor()
    }

    /// The stored value bit for bit, which [`Self::restore`] writes back.
    pub(crate) fn stored(&self) -> Num {
        match &self.0 {
            Repr::I32(v) => Num::I64(i64::from(**v)),
            Repr::I64(v) => Num::I64(**v),
            Repr::F32(v) => Num::F64(f64::from(**v)),
            Repr::F64(v) => Num::F64(**v),
        }
    }

    /// Commit a scrubbed value: `from` moved by `offset`, a non-finite one from [`Num::anchor`],
    /// stored under `rule`. The
    /// integer target adds the nearest whole step; the float target snaps to
    /// `rule.decimals` (`1.98457…` at 3 → `1.985`). Under a step grid the sum lands on the grid,
    /// and the grid point is the value: no decimals round it off the grid (a step of 0.125 at 2
    /// decimals keeps 0.125). Returns whether the stored value changed.
    pub(crate) fn commit_drag(&mut self, from: Num, offset: f64, rule: StoreRule) -> bool {
        let anchor = from.anchor();
        let range = match &self.0 {
            Repr::I32(_) => Some(I32_RANGE),
            Repr::I64(_) => Some(I64_RANGE),
            Repr::F32(_) | Repr::F64(_) => None,
        };
        if let Some(range) = range {
            // Saturating casts: travel past the domain stops at its end.
            let (whole, part) = match anchor {
                Num::I64(a) => (a.saturating_add(offset.trunc() as i64), offset.fract()),
                Num::F64(a) => {
                    let to = a + offset;
                    (to.trunc() as i64, to.fract())
                }
            };
            if let Some(point) = rule.snapped_whole(whole, part, range) {
                return self.store_whole(point, rule);
            }
        }
        let (anchor, offset) = match rule.step {
            Some(_) => (Num::F64(rule.snapped(anchor.widen() + offset)), 0.0),
            None => (anchor, offset),
        };
        let whole = || match anchor {
            Num::I64(a) => a.saturating_add(whole_step(offset)),
            Num::F64(a) => whole_step(a + offset),
        };
        let snapped = || match rule.step {
            Some(_) => anchor.widen(),
            None => round_to_decimals(anchor.widen() + offset, rule.decimals),
        };
        match &mut self.0 {
            Repr::I32(v) => store_int(*v, whole(), rule, I32_RANGE),
            Repr::I64(v) => store_int(*v, whole(), rule, I64_RANGE),
            Repr::F32(v) => store_f32(v, snapped(), rule),
            Repr::F64(v) => store_f64(v, snapped(), rule),
        }
    }

    /// Store where `travel` sends the value under `keys`, onto `rule`, and answer whether it
    /// moved. The steps and pages add to the stored number through [`Self::commit_drag`], so an
    /// integer past 2^53 moves by whole steps where a round trip through `f64` could store a
    /// lower value; an end key on an unbounded side, and keys that ask for nothing, move nothing.
    pub(crate) fn commit_travel(
        &mut self,
        travel: Travel,
        keys: TravelRule,
        rule: StoreRule,
    ) -> bool {
        let end = |bound: f64| bound.is_finite().then_some(bound);
        match travel.end {
            Some(AxisEnd::Start) => end(keys.min).is_some_and(|min| self.commit_value(min, rule)),
            Some(AxisEnd::End) => end(keys.max).is_some_and(|max| self.commit_value(max, rule)),
            None if travel.is_still() => false,
            None => {
                let by = f64::from(travel.steps) * keys.step + f64::from(travel.pages) * keys.page;
                self.commit_drag(self.read(), by, rule)
            }
        }
    }

    /// Commit an absolute `value` named by a track position; an integer target rounds it whole.
    pub(crate) fn commit_value(&mut self, value: f64, rule: StoreRule) -> bool {
        self.commit_drag(Num::F64(value), 0.0, rule)
    }

    /// One unit of the last shown digit: `1` for the integer target, `10^-decimals`
    /// for the float one.
    fn unit(&self, decimals: usize) -> f64 {
        match &self.0 {
            Repr::I32(_) | Repr::I64(_) => 1.0,
            Repr::F32(_) | Repr::F64(_) => 1.0 / decimal_shift(decimals),
        }
    }

    /// What one arrow moves this value by: `step`, at least 1 on an integer, or a half step would
    /// round back to where it began; with no step `free`, at least one [unit](Self::unit).
    pub(crate) fn arrow_step(&self, step: Option<f64>, free: f64, decimals: usize) -> f64 {
        match (step, &self.0) {
            (Some(step), Repr::I32(_) | Repr::I64(_)) => step.max(1.0),
            (Some(step), Repr::F32(_) | Repr::F64(_)) => step,
            (None, _) => free.max(self.unit(decimals)),
        }
    }

    fn store_whole(&mut self, next: i64, rule: StoreRule) -> bool {
        match &mut self.0 {
            Repr::I32(v) => store_int(*v, next, rule, I32_RANGE),
            Repr::I64(v) => store_int(*v, next, rule, I64_RANGE),
            Repr::F32(_) | Repr::F64(_) => unreachable!("a float target holds no whole number"),
        }
    }

    /// Write back `value` exactly, undoing a canceled edit; returns whether it changed.
    pub(crate) fn restore(&mut self, value: Num) -> bool {
        let changed = !self.stored().same_bits(value);
        match (&mut self.0, value) {
            (Repr::I32(v), Num::I64(n)) => {
                **v = i32::try_from(n).expect("the restored value came from this i32");
            }
            (Repr::I64(v), Num::I64(n)) => **v = n,
            // Exact: the value widened from this `f32`.
            (Repr::F32(v), Num::F64(n)) => **v = n as f32,
            (Repr::F64(v), Num::F64(n)) => **v = n,
            (_, value) => unreachable!("{value:?} restored into a binding of the other type"),
        }
        changed
    }

    /// The value at `decimals` places, then `suffix`, interned for this frame.
    pub(crate) fn label(&self, ui: &mut Ui, decimals: usize, suffix: &str) -> InternedStr {
        match &self.0 {
            Repr::I32(v) => ui.fmt(format_args!("{}{suffix}", **v)),
            Repr::I64(v) => ui.fmt(format_args!("{}{suffix}", **v)),
            Repr::F32(v) => ui.fmt(format_args!("{:.*}{suffix}", decimals, **v)),
            Repr::F64(v) => ui.fmt(format_args!("{:.*}{suffix}", decimals, **v)),
        }
    }

    pub(crate) fn edit_string(&self) -> String {
        match &self.0 {
            Repr::I32(v) => v.to_string(),
            Repr::I64(v) => v.to_string(),
            Repr::F32(v) => format!("{:?}", **v),
            Repr::F64(v) => format!("{:?}", **v),
        }
    }

    /// `text`, without the space around it, as this target's number, one past what the target
    /// holds as the nearest it does. `None` for text that is no number, NaN and infinity among it,
    /// as a stored one would poison every later scrub.
    pub(crate) fn parse(&self, text: &str) -> Option<Num> {
        let text = text.trim();
        match &self.0 {
            // As `i64`: widening through `f64` would lose low bits past 2^53.
            Repr::I32(_) | Repr::I64(_) => match text.parse::<i64>() {
                Ok(n) => Some(Num::I64(n)),
                Err(error) => match error.kind() {
                    IntErrorKind::PosOverflow => Some(Num::I64(i64::MAX)),
                    IntErrorKind::NegOverflow => Some(Num::I64(i64::MIN)),
                    _ => None,
                },
            },
            // Digits tell an overflow, which parses to infinity, from the word for one.
            Repr::F32(_) | Repr::F64(_) => text
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() || text.bytes().any(|b| b.is_ascii_digit()))
                .map(|n| Num::F64(n.clamp(f64::MIN, f64::MAX))),
        }
    }

    /// Store `typed`, a number [`Self::parse`] read, clamped into `rule`'s bounds: its digits past
    /// `rule`'s decimals stay, unless a step grid takes it to its nearest point. Returns whether
    /// the stored value changed.
    pub(crate) fn commit_typed(&mut self, typed: Num, rule: StoreRule) -> bool {
        if rule.step.is_some() {
            return self.commit_drag(typed, 0.0, rule);
        }
        match (&mut self.0, typed) {
            (Repr::I32(v), Num::I64(n)) => store_int(*v, n, rule, I32_RANGE),
            (Repr::I64(v), Num::I64(n)) => store_int(*v, n, rule, I64_RANGE),
            (Repr::F32(v), Num::F64(n)) => store_f32(v, n, rule),
            (Repr::F64(v), Num::F64(n)) => store_f64(v, n, rule),
            (_, typed) => unreachable!("{typed:?} typed into a binding of the other type"),
        }
    }
}

/// Store `next` clamped into `rule`'s bounds and the slot's own `range`, answering whether the
/// value moved. The bounds close in to the integers inside them (`0.5..=10.0` stores no 0, where
/// a truncating cast let it through); a range holding no integer clamps to the two either side, and
/// one outside `range` to the end of `range` nearest it.
fn store_int<T>(slot: &mut T, next: i64, rule: StoreRule, range: RangeInclusive<i64>) -> bool
where
    T: Copy + PartialEq + TryFrom<i64>,
{
    // The saturating casts pin an unbounded rule to the `i64` range.
    let lo = (rule.lo.ceil() as i64).clamp(*range.start(), *range.end());
    let hi = (rule.hi.floor() as i64).clamp(*range.start(), *range.end());
    let next = next.clamp(lo.min(hi), hi.max(lo));
    let next = T::try_from(next)
        .ok()
        .expect("clamped into the slot's range");
    let changed = *slot != next;
    *slot = next;
    changed
}

const I32_RANGE: RangeInclusive<i64> = i32::MIN as i64..=i32::MAX as i64;

const I64_RANGE: RangeInclusive<i64> = i64::MIN..=i64::MAX;

/// The float half of [`store_int`]. `+ 0.0` turns `-0.0` into `+0.0`, which the clamp may
/// pass through and print as "-0.00"; the comparison is bit-exact. A sum past the largest number
/// stores that one, never an infinity.
fn store_f64(slot: &mut f64, next: f64, rule: StoreRule) -> bool {
    let next = rule.clamp(next).clamp(f64::MIN, f64::MAX) + 0.0;
    let changed = slot.to_bits() != next.to_bits();
    *slot = next;
    changed
}

/// [`store_f64`] for an `f32` slot: clamped and snapped in `f64`, then rounded to the nearest
/// `f32`, as the slot holds no more.
fn store_f32(slot: &mut f32, next: f64, rule: StoreRule) -> bool {
    let held = f64::from(f32::MIN)..=f64::from(f32::MAX);
    let next = (rule.clamp(next).clamp(*held.start(), *held.end()) + 0.0) as f32;
    let changed = slot.to_bits() != next.to_bits();
    *slot = next;
    changed
}

impl<'a> From<&'a mut i32> for BoundNum<'a> {
    fn from(v: &'a mut i32) -> Self {
        Self(Repr::I32(v))
    }
}

impl<'a> From<&'a mut f32> for BoundNum<'a> {
    fn from(v: &'a mut f32) -> Self {
        Self(Repr::F32(v))
    }
}

impl<'a> From<&'a mut i64> for BoundNum<'a> {
    fn from(v: &'a mut i64) -> Self {
        Self(Repr::I64(v))
    }
}

impl<'a> From<&'a mut f64> for BoundNum<'a> {
    fn from(v: &'a mut f64) -> Self {
        Self(Repr::F64(v))
    }
}

/// The whole step nearest `offset`; the saturating cast pins huge travel and maps
/// NaN to 0.
const fn whole_step(offset: f64) -> i64 {
    offset.round() as i64
}

const WHOLE_ONLY: f64 = (1u64 << f64::MANTISSA_DIGITS) as f64;

/// Round `v` to `decimals` fractional digits. Dividing by `10^decimals` lands on
/// the nearest f64 to a short decimal. Past [`WHOLE_ONLY`] the value is returned as
/// is, as shifting `1e308` would overflow to infinity.
fn round_to_decimals(v: f64, decimals: usize) -> f64 {
    let p = decimal_shift(decimals);
    let shifted = v * p;
    if shifted.abs() < WHOLE_ONLY {
        shifted.round() / p
    } else {
        v
    }
}

/// The fewest decimals that write `v` back exactly, at most [`MAX_DECIMALS`]: 1 for 0.1, 3 for
/// 0.125, 0 for a whole number, and the most for a value no decimals end, as 1/3.
fn decimal_digits(v: f64) -> usize {
    (0..MAX_DECIMALS)
        .find(|&decimals| round_to_decimals(v, decimals) == v)
        .unwrap_or(MAX_DECIMALS)
}

/// `10^decimals`; `decimals` is at most [`MAX_DECIMALS`].
fn decimal_shift(decimals: usize) -> f64 {
    debug_assert!(
        decimals <= MAX_DECIMALS,
        "decimals is coerced at the setter"
    );
    10f64.libm_powi(decimals as i32)
}

#[cfg(test)]
mod tests;
