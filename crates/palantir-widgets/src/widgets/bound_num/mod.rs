//! [`Numeric`]: the numbers a value widget takes, and the target it reads and writes one through.

use std::fmt;
use std::num::IntErrorKind;
use std::ops::{Range, RangeInclusive};

use palantir_core::InternedStr;
use palantir_core::widget::{Recorder, Travel};

/// The numeric target a value widget's one body reads and writes, whatever the number's type: an
/// `f32`, `f64`, `i32` or `i64`, borrowed. Opaque, so [`sealed::Bind`] is the one way in.
#[expect(
    unnameable_types,
    reason = "sealed: `sealed::Bind` names it, code outside the crate never does"
)]
#[derive(Debug)]
pub struct BoundNum<'a>(Repr<'a>);

/// A number a [`Slider`](crate::Slider) or a [`DragValue`](crate::DragValue) takes and hands back:
/// `f32`, `f64`, `i32` or `i64`, as egui's `Numeric` covers its own. Sealed.
pub trait Numeric: sealed::Bind + Copy + 'static {}

impl<T: sealed::Bind + Copy + 'static> Numeric for T {}

/// A [`Numeric`] with digits after the point, `f32` or `f64`, which
/// [`DragValue::decimals`](crate::DragValue::decimals) and
/// [`Slider::decimals`](crate::Slider::decimals) round to. An integer has none:
///
/// ```compile_fail,E0599
/// # use palantir_widgets::DragValue;
/// let _ = DragValue::new(3_i32).decimals(2);
/// ```
///
/// ```compile_fail,E0599
/// # use palantir_widgets::Slider;
/// let _ = Slider::new(3_i32, 0.0..=10.0).decimals(2);
/// ```
pub trait Fractional: Numeric {}

impl Fractional for f32 {}

impl Fractional for f64 {}

pub(crate) mod sealed {
    use crate::widgets::bound_num::{BoundNum, Repr};

    #[expect(
        unnameable_types,
        reason = "sealed: code outside the crate may use it, never name or implement it"
    )]
    pub trait Bind {
        /// This number as the target a widget's one body, whatever the type, reads and writes.
        fn bind(&mut self) -> BoundNum<'_>;
    }

    impl Bind for i32 {
        fn bind(&mut self) -> BoundNum<'_> {
            BoundNum(Repr::I32(self))
        }
    }

    impl Bind for i64 {
        fn bind(&mut self) -> BoundNum<'_> {
            BoundNum(Repr::I64(self))
        }
    }

    impl Bind for f32 {
        fn bind(&mut self) -> BoundNum<'_> {
            BoundNum(Repr::F32(self))
        }
    }

    impl Bind for f64 {
        fn bind(&mut self) -> BoundNum<'_> {
            BoundNum(Repr::F64(self))
        }
    }
}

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
/// would store a rounded number over the exact one; an `f32` widens to `f64` exactly. Equal bit
/// for bit, so a NaN is itself and a float's `-0.0` is not `0.0`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Num {
    I64(i64),
    F64(f64),
}

impl PartialEq for Num {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::I64(a), Self::I64(b)) => a == b,
            (Self::F64(a), Self::F64(b)) => a.to_bits() == b.to_bits(),
            (Self::I64(_), Self::F64(_)) | (Self::F64(_), Self::I64(_)) => false,
        }
    }
}

impl Num {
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
    /// The widget's `min`, which may be `hi`.
    min: f64,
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
            min,
            step: None,
        }
    }

    /// The rule with every stored value on the grid of `step` from `min`, the widget's
    /// [`step`](crate::Slider::step); `None` keeps the values continuous.
    pub(crate) const fn step(mut self, step: Option<f64>) -> Self {
        self.step = step;
        self
    }

    /// Where the grid of `step` starts: the widget's `min`, for a `whole` target the first whole
    /// number inside it. Zero while `min` is unbounded, or so large that an `f64` cannot tell a step
    /// from it.
    fn grid_anchor(self, step: f64, whole: bool) -> f64 {
        let min = match (whole, self.min > self.lo) {
            (false, _) => self.min,
            (true, false) => self.min.ceil(),
            (true, true) => self.min.floor(),
        };
        if min.abs() < step * WHOLE_ONLY {
            min
        } else {
            0.0
        }
    }

    /// `value` on the grid point nearest it inside the bounds, so a span that is no multiple of
    /// the step ends on its last grid value (`0..=10` by 4 takes 10 to 8); no grid passes the
    /// value through.
    fn snapped(self, value: f64) -> f64 {
        match self.step {
            Some(step) => self.snapped_from(self.grid_anchor(step, false), step, value),
            None => value,
        }
    }

    /// [`Self::snapped`] on the grid of `step` from `anchor`. The point is rounded to the digits
    /// the step and the anchor hold, where decimals end both, so the third step of 0.1 is 0.3, not
    /// `3.0 * 0.1`, as Blink's `StepRange` steps in decimal.
    fn snapped_from(self, anchor: f64, step: f64, value: f64) -> f64 {
        let first = steps_to(self.lo, anchor, step, f64::ceil);
        let last = steps_to(self.hi, anchor, step, f64::floor);
        let k = ((value - anchor) / step).round().clamp(first, last);
        let point = anchor + k * step;
        match (decimal_digits(step), decimal_digits(anchor)) {
            (Some(step), Some(anchor)) => round_to_decimals(point, step.max(anchor)),
            _ => point,
        }
    }

    /// Where a whole target's move to `whole + part` lands on the grid of `step`, inside `range`,
    /// the target's own: the nearest grid point, exact where an `f64` is not, or the whole number
    /// nearest it on a grid that holds fractions.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the step and the anchor are whole and inside the `i64` range, and a step count \
                  past `i128`, as an unbounded side's, saturates"
    )]
    fn snapped_whole(self, step: f64, whole: i64, part: f64, range: RangeInclusive<i64>) -> i64 {
        let is_i64 = |v: f64| v.fract() == 0.0 && I64_SPAN.contains(&v);
        let anchor = self.grid_anchor(step, true);
        if !is_i64(step) || !is_i64(anchor) {
            return whole_step(self.snapped_from(anchor, step, whole as f64 + part));
        }
        let first = steps_to(self.lo, anchor, step, f64::ceil) as i128;
        let last = steps_to(self.hi, anchor, step, f64::floor) as i128;
        let (step, anchor) = (step as i128, anchor as i128);
        let first = first.max(-(anchor - i128::from(*range.start())).div_euclid(step));
        let last = last.min((i128::from(*range.end()) - anchor).div_euclid(step));
        let span = i128::from(whole) - anchor;
        let rest = ((span % step) as f64 + part) / step as f64;
        let k = (span / step + rest.round() as i128).max(first).min(last);
        (anchor + k * step) as i64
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

    /// The stored value bit for bit, which [`Self::store`] writes back.
    pub(crate) fn stored(&self) -> Num {
        match &self.0 {
            Repr::I32(v) => Num::I64(i64::from(**v)),
            Repr::I64(v) => Num::I64(**v),
            Repr::F32(v) => Num::F64(f64::from(**v)),
            Repr::F64(v) => Num::F64(**v),
        }
    }

    /// The whole numbers an integer target holds; `None` for a float one.
    const fn whole_range(&self) -> Option<RangeInclusive<i64>> {
        match &self.0 {
            Repr::I32(_) => Some(i32::MIN as i64..=i32::MAX as i64),
            Repr::I64(_) => Some(i64::MIN..=i64::MAX),
            Repr::F32(_) | Repr::F64(_) => None,
        }
    }

    /// What the target holds for `from` moved by `offset` under `rule`, a non-finite `from` moved
    /// from [`Num::anchor`]. The integer target adds the nearest whole step; the float target snaps
    /// to `rule.decimals` (`1.98457…` at 3 → `1.985`). Under a step grid the sum lands on the grid,
    /// and the grid point is the value: no decimals round it off the grid (a step of 0.125 at 2
    /// decimals keeps 0.125).
    fn moved(&self, from: Num, offset: f64, rule: StoreRule) -> Num {
        let from = from.anchor();
        let to = if let Some(range) = self.whole_range() {
            // Saturating casts: travel past the domain stops at its end.
            Num::I64(match (rule.step, from) {
                (None, Num::I64(a)) => a.saturating_add(whole_step(offset)),
                (None, Num::F64(a)) => whole_step(a + offset),
                (Some(step), Num::I64(a)) => {
                    let whole = a.saturating_add(offset.trunc() as i64);
                    rule.snapped_whole(step, whole, offset.fract(), range)
                }
                (Some(step), Num::F64(a)) => {
                    let to = a + offset;
                    rule.snapped_whole(step, to.trunc() as i64, to.fract(), range)
                }
            })
        } else {
            let to = from.widen() + offset;
            Num::F64(match rule.step {
                Some(_) => rule.snapped(to),
                None => round_to_decimals(to, rule.decimals),
            })
        };
        self.held(to, rule)
    }

    /// `value` as the target holds it: clamped into `rule`'s bounds and into what the target can
    /// hold, a float rounded to the nearest the target has, `-0.0` as `0.0`. An integer target's
    /// bounds close in to the integers inside them (`0.5..=10.0` holds no 0, where a truncating
    /// cast let it through); a range holding no integer clamps to the two either side, and one
    /// outside what the target can hold to the end nearest it.
    fn held(&self, value: Num, rule: StoreRule) -> Num {
        match (self.whole_range(), value) {
            (Some(range), Num::I64(n)) => {
                // The saturating casts pin an unbounded rule to the `i64` range.
                let lo = (rule.lo.ceil() as i64).clamp(*range.start(), *range.end());
                let hi = (rule.hi.floor() as i64).clamp(*range.start(), *range.end());
                Num::I64(n.clamp(lo.min(hi), hi.max(lo)))
            }
            (None, Num::F64(n)) => {
                let n = rule.clamp(n);
                let n = if matches!(self.0, Repr::F32(_)) {
                    f64::from(n.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32)
                } else {
                    n.clamp(f64::MIN, f64::MAX)
                };
                Num::F64(n + 0.0)
            }
            (_, value) => unreachable!("{value:?} for a binding of the other type"),
        }
    }

    /// Write `value`, one the target holds: what [`Self::moved`] or [`Self::held`] answered, or
    /// [`Self::stored`] did before. Returns whether it changed. The one place a number is written.
    /// Refused: a store for each kind of number, and one more to undo an edit.
    pub(crate) fn store(&mut self, value: Num) -> bool {
        let changed = self.stored() != value;
        match (&mut self.0, value) {
            (Repr::I32(v), Num::I64(n)) => {
                **v = i32::try_from(n).expect("a value this i32 holds");
            }
            (Repr::I64(v), Num::I64(n)) => **v = n,
            // Exact: the value widened from an `f32`.
            (Repr::F32(v), Num::F64(n)) => **v = n as f32,
            (Repr::F64(v), Num::F64(n)) => **v = n,
            (_, value) => unreachable!("{value:?} stored into a binding of the other type"),
        }
        changed
    }

    /// Store a scrubbed value: `from` [moved](Self::moved) by `offset`. Returns whether the stored
    /// value changed.
    pub(crate) fn commit_drag(&mut self, from: Num, offset: f64, rule: StoreRule) -> bool {
        self.store(self.moved(from, offset, rule))
    }

    /// Store where `travel` sends the value under `keys`, onto `rule`, and answer whether it
    /// moved. The steps and pages add to the stored number, so an integer past 2^53 moves by whole
    /// steps where a round trip through `f64` could store a lower value. An end key on an unbounded
    /// side moves nothing; so do steps toward a bound past the last grid value, whose nearest one
    /// lies back, as HTML's `stepUp` returns
    /// (<https://html.spec.whatwg.org/multipage/input.html#dom-input-stepup>).
    pub(crate) fn commit_travel(
        &mut self,
        travel: Travel,
        keys: TravelRule,
        rule: StoreRule,
    ) -> bool {
        let end = |bound: f64| bound.is_finite().then_some(bound);
        let by = match travel {
            Travel::Steps(steps) => f64::from(steps) * keys.step,
            Travel::Pages(pages) => f64::from(pages) * keys.page,
            Travel::Start => {
                return end(keys.min).is_some_and(|min| self.commit_value(min, rule));
            }
            Travel::End => {
                return end(keys.max).is_some_and(|max| self.commit_value(max, rule));
            }
        };
        let from = self.read();
        let to = self.moved(from, by, rule);
        let moves = match (from, to) {
            (Num::I64(from), Num::I64(to)) => to.cmp(&from),
            _ => to.widen().total_cmp(&from.widen()),
        };
        (moves.is_eq() || moves == by.total_cmp(&0.0)) && self.store(to)
    }

    /// Commit an absolute `value` named by a track position; an integer target rounds it whole.
    pub(crate) fn commit_value(&mut self, value: f64, rule: StoreRule) -> bool {
        self.commit_drag(Num::F64(value), 0.0, rule)
    }

    /// The whole units of the last shown digit nearest `free`, at least one: a unit is 1 for the
    /// integer target and `10^-decimals` for the float one, so a move by them and one back return
    /// to where they began.
    pub(crate) fn whole_units(&self, free: f64, decimals: usize) -> f64 {
        let shift = if self.whole_range().is_some() {
            1.0
        } else {
            decimal_shift(decimals)
        };
        (free * shift).round().max(1.0) / shift
    }

    /// What one arrow moves this value by: `step`, at least 1 on an integer, or a half step would
    /// round back to where it began; with no step `free` in [whole units](Self::whole_units).
    pub(crate) fn arrow_step(&self, step: Option<f64>, free: f64, decimals: usize) -> f64 {
        match step {
            Some(step) if self.whole_range().is_some() => step.max(1.0),
            Some(step) => step,
            None => self.whole_units(free, decimals),
        }
    }

    /// The value at `decimals` places, then `suffix`, interned for this frame.
    pub(crate) fn label(&self, ui: &mut Recorder, decimals: usize, suffix: &str) -> InternedStr {
        match &self.0 {
            Repr::I32(v) => ui.intern_fmt(format_args!("{}{suffix}", **v)),
            Repr::I64(v) => ui.intern_fmt(format_args!("{}{suffix}", **v)),
            Repr::F32(v) => ui.intern_fmt(format_args!("{:.*}{suffix}", decimals, **v)),
            Repr::F64(v) => ui.intern_fmt(format_args!("{:.*}{suffix}", decimals, **v)),
        }
    }

    /// The value with every digit it holds, as its editor shows it.
    pub(crate) fn edit_text(&self) -> impl fmt::Display {
        match &self.0 {
            Repr::I32(v) => EditText::Whole(i64::from(**v)),
            Repr::I64(v) => EditText::Whole(**v),
            Repr::F32(v) => EditText::Single(**v),
            Repr::F64(v) => EditText::Double(**v),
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
        let value = match rule.step {
            Some(_) => self.moved(typed, 0.0, rule),
            None => self.held(typed, rule),
        };
        self.store(value)
    }
}

/// What [`BoundNum::edit_text`] writes, a float the shortest way that reads back exactly.
enum EditText {
    Whole(i64),
    Single(f32),
    Double(f64),
}

impl fmt::Display for EditText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole(v) => write!(f, "{v}"),
            Self::Single(v) => write!(f, "{v:?}"),
            Self::Double(v) => write!(f, "{v:?}"),
        }
    }
}

/// The `f64`s an `i64` holds, the whole ones among them.
const I64_SPAN: Range<f64> = i64::MIN as f64..-(i64::MIN as f64);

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

/// The fewest decimals that write `v` back exactly: 1 for 0.1, 3 for 0.125 and 0 for a whole
/// number. `None` for a value [`MAX_DECIMALS`] do not end, as 1/3, or one smaller than they reach.
fn decimal_digits(v: f64) -> Option<usize> {
    (0..=MAX_DECIMALS).find(|&decimals| round_to_decimals(v, decimals) == v)
}

/// The whole count of `step`s from `anchor` to `bound`, rounded by `inward` unless the count is
/// whole. A span that is a whole number of steps divides a few ulps off (`0.3 / 0.1` is
/// `2.9999999999999996`), so a product within the slack of the span is the whole count. The bound,
/// the anchor, their difference, the step times the count and the product each round by at most
/// half an ulp, which adds up to `EPSILON * (0.5 * (|bound| + |anchor|) + 1.5 * |span|)`, under the
/// slack as `|span|` is at most `|bound| + |anchor|`. An unbounded side counts infinite steps.
fn steps_to(bound: f64, anchor: f64, step: f64, inward: fn(f64) -> f64) -> f64 {
    let span = bound - anchor;
    let count = span / step;
    let slack = f64::EPSILON * (bound.abs() + anchor.abs() + span.abs());
    if (count.round() * step - span).abs() <= slack {
        count.round()
    } else {
        inward(count)
    }
}

/// `10^n` for each count of decimals, all of which an `f64` holds exactly.
const POWERS_OF_TEN: [f64; MAX_DECIMALS + 1] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
];

/// `10^decimals`; `decimals` is at most [`MAX_DECIMALS`].
const fn decimal_shift(decimals: usize) -> f64 {
    debug_assert!(
        decimals <= MAX_DECIMALS,
        "decimals is coerced at the setter"
    );
    POWERS_OF_TEN[decimals]
}

#[cfg(test)]
mod tests;
