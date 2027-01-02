//! Paint-time animation a widget registers per shape: [`PaintAnimation`] in,
//! [`paint_mod::PaintMod`] out, stored per tree by `scene::tree::paint_animations`.
//!
//! It does not affect layout, hit-test or structure. Unlike `crate::animation`, sampling is a pure
//! function of `now` at encode time, so irregular `dt` does not drift.
//!
//! An animation drives alpha, rotation, or both, and gives an effect its time: the time into the
//! current pass, so it keeps its precision however long the run. Translation and scale would need
//! a swept union the cascade can't bound without sampling; a rotation's cover is the same square at
//! every angle. Refused for an effect's time: one global clock (Godot `TIME`, Shadertoy), which
//! wraps and loses precision; time the app passes (SwiftUI `TimelineView`), which damage cannot
//! see.
//!
//! A turn rotates any shape kind about its owner box's center, at paint time only; it is not a
//! rotation in `TranslateScale`, whose axis-aligned rects the scissor and hit-test math rely on.
//! Damage takes the square the shape's bound sweeps, so no angle reaches the cascade. Each kind
//! turns where its geometry is cheapest to turn: points in the composer (polyline, curve) or the
//! encoder (triangle), a complex scale in the instance (mesh), the vertex shader (quad, image,
//! where the fragment works in the unturned frame and keeps the AA width), a turned instance
//! buffer (text, icons, so an unturned glyph keeps its size). Refused: tessellating quads and
//! text into meshes, which loses the SDF's AA and the instanced batching; drawing a turned shape
//! offscreen and compositing it, a pass and a texture per shape.

pub(crate) mod paint_mod;

use std::f32::consts::TAU;
use std::hash;
use std::num::{NonZeroU32, NonZeroU128};
use std::time::Duration;

use crate::animation::motion_role::MotionRole;
use crate::animation::paint_curve::PaintCurve;
use crate::common::hash::word::Word;
use crate::primitives::math::domain;
use crate::primitives::math::float_hash;
use crate::primitives::math::lerp::Lerp;
use crate::shape::paint_animation::paint_mod::PaintMod;

const NANOS_PER_SEC: u128 = 1_000_000_000;

const RANGE_RULE: &str = "the ends of a paint animation's range must be finite";

/// What an animation's unit value drives. Both channels ride one curve. With neither, the
/// animation only gives an effect its time ([`PaintAnimation::clock`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct PaintChannels {
    /// Alpha multiplier over its range. `None` leaves opacity alone. The sample is clamped to
    /// `0..=1`, `0` if not finite.
    alpha: Option<PaintRange>,
    /// Full turns about the owner box's center. `None` leaves orientation alone; non-finite reads
    /// as no turn.
    turn: Option<PaintRange>,
}

/// The values a channel moves between as its curve goes from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PaintRange {
    /// The value at the curve's 0.
    from: f32,
    /// The value at the curve's 1.
    to: f32,
}

impl PaintRange {
    #[track_caller]
    const fn new(from: f32, to: f32) -> Self {
        assert!(from.is_finite(), "{}", RANGE_RULE);
        assert!(to.is_finite(), "{}", RANGE_RULE);
        Self { from, to }
    }

    /// The value at the curve's output `t`.
    fn at(self, t: f32) -> f32 {
        f32::lerp(&self.from, &self.to, t)
    }
}

/// How often the curve is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaintSteps {
    /// Read at every frame's exact phase.
    Continuous,
    /// Hold one value per `1/n` of the period and wake only on boundaries, so a blinking caret
    /// asks for no identical frames. Non-zero by type.
    Steps(NonZeroU32),
}

/// When the first pass of the curve begins and what follows it. A start is an absolute time of the
/// frame clock ([`Window::now`](crate::Window::now)); before it the phase is zero.
///
/// Each repeat holds its own start, so a single pass cannot be made without one: from time zero it
/// would have ended before most frames. As Web Animations leaves a start time "unresolved" until it
/// is given ([start time](https://drafts.csswg.org/web-animations-1/#animation-start-time)).
/// Refused: a start beside the repeat, zero unless set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintRepeat {
    /// One pass, then hold the end value.
    Once {
        /// When the pass begins.
        started_at: Duration,
    },
    /// Repeat while the shape is recorded.
    Forever {
        /// When the first pass begins: zero keeps shapes of one period in step.
        started_at: Duration,
    },
    /// Repeat, then paint as if unanimated.
    ///
    /// Evaluated here because a paint-only wake runs no widget code, so a record-time cutoff
    /// would never fire.
    Settle {
        /// When the first pass begins.
        started_at: Duration,
        /// How long after the start the passes stop.
        after: Duration,
    },
    /// No pass runs: the end of one pass holds at every time, and an effect reads the period as
    /// its time. What reduced motion makes of a decorative `Once`, as Android's animator duration
    /// scale of 0 ends each animation at once
    /// ([`ANIMATOR_DURATION_SCALE`](https://developer.android.com/reference/android/provider/Settings.Global#ANIMATOR_DURATION_SCALE)).
    Held,
}

impl PaintRepeat {
    /// When the first pass begins; `None` where no pass runs.
    const fn started_at(self) -> Option<Duration> {
        match self {
            Self::Once { started_at }
            | Self::Forever { started_at }
            | Self::Settle { started_at, .. } => Some(started_at),
            Self::Held => None,
        }
    }
}

/// When an animation runs, and how finely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PaintTiming {
    /// One pass of the curve. A zero period finishes each pass instantly: `Once` holds the end
    /// value, a repeat the start value.
    period: Duration,
    /// When the passes begin, how many run, and whether they settle.
    repeat: PaintRepeat,
    /// Continuous, or quantized.
    steps: PaintSteps,
}

/// A paint-time animation: what it drives, when it runs, and the curve between.
///
/// Sampled by the encoder, so the recorded subtree is byte-identical every frame and its layout
/// cache entry survives, unlike [`Recorder::animate`](crate::widget::Recorder::animate) with
/// [`Recorder::request_repaint`](crate::widget::Recorder::request_repaint).
///
/// Hand one to [`AddedShape::animate`](crate::AddedShape::animate).
/// ```
/// # use palantir_core::Easing;
/// # use palantir_core::{PaintAnimation, PaintCurve, PaintRepeat};
/// # use std::time::Duration;
/// # fn demo(shown_at: Duration) {
/// // Fade in over 240 ms from the frame the shape showed on, easing out, and stay.
/// let fade = PaintAnimation::alpha(0.0, 1.0)
///     .with_period(Duration::from_millis(240))
///     .with_repeat(PaintRepeat::Once { started_at: shown_at })
///     .with_curve(Easing::OutCubic);
///
/// // Breathe, forever.
/// let pulse = PaintAnimation::alpha(0.4, 1.0)
///     .with_period(Duration::from_secs(2))
///     .with_curve(PaintCurve::SINE);
/// # }
/// ```
///
/// No `PartialEq`: curves compare by address.
#[derive(Clone, Copy, Debug)]
#[must_use]
pub struct PaintAnimation {
    /// What the animation drives.
    channels: PaintChannels,
    /// When it runs, and how finely.
    timing: PaintTiming,
    /// Phase in, value out.
    curve: PaintCurve,
    /// Whether it runs under reduced motion; decorative by default.
    motion: MotionRole,
}

impl PaintAnimation {
    /// The curve hashes by address: folded addresses mean identical code, and a split costs only
    /// a spare repaint.
    pub(crate) fn hash_static(&self, h: &mut impl hash::Hasher) {
        let PaintChannels { alpha, turn } = self.channels;
        let PaintTiming {
            period,
            repeat,
            steps,
        } = self.timing;
        let (repeat, times) = match repeat {
            PaintRepeat::Once { started_at } => (0, [Some(started_at), None]),
            PaintRepeat::Forever { started_at } => (1, [Some(started_at), None]),
            PaintRepeat::Settle { started_at, after } => (2, [Some(started_at), Some(after)]),
            PaintRepeat::Held => (3, [None; 2]),
        };
        let steps = match steps {
            PaintSteps::Continuous => 0,
            PaintSteps::Steps(n) => n.get(),
        };
        // What follows is told by the leading word: which channels animate and which times the
        // repeat holds.
        h.write_u64(
            Word::new()
                .bit(alpha.is_some())
                .bit(turn.is_some())
                .u2(repeat)
                .u32(steps)
                .get(),
        );
        for PaintRange { from, to } in [alpha, turn].into_iter().flatten() {
            h.write_u64(
                Word::new()
                    .u32(float_hash::eq_bits(from))
                    .u32(float_hash::eq_bits(to))
                    .get(),
            );
        }
        h.write_u128(period.as_nanos());
        for time in times.into_iter().flatten() {
            h.write_u128(time.as_nanos());
        }
        hash::Hash::hash(&self.curve, h);
    }

    const fn new(channels: PaintChannels) -> Self {
        Self {
            channels,
            timing: PaintTiming {
                period: Duration::from_secs(1),
                repeat: PaintRepeat::Forever {
                    started_at: Duration::ZERO,
                },
                steps: PaintSteps::Continuous,
            },
            curve: PaintCurve::LINEAR,
            motion: MotionRole::Decorative,
        }
    }

    /// Animate opacity from `from` to `to`. [`Self::with_alpha`] adds the channel to an existing
    /// animation; `turn` and [`Self::with_turn`] pair the same way.
    ///
    /// # Panics
    ///
    /// Unless both ends are finite.
    #[track_caller]
    pub const fn alpha(from: f32, to: f32) -> Self {
        Self::new(PaintChannels {
            alpha: Some(PaintRange::new(from, to)),
            turn: None,
        })
    }

    /// Animate rotation from `from` to `to`, in full turns.
    ///
    /// # Panics
    ///
    /// Unless both ends are finite.
    #[track_caller]
    pub const fn turn(from: f32, to: f32) -> Self {
        Self::new(PaintChannels {
            alpha: None,
            turn: Some(PaintRange::new(from, to)),
        })
    }

    /// Drive no channel: only give an effect ([`EffectPaint`](crate::EffectPaint)) its
    /// time, the seconds into the current pass. Without an animation an effect's time is 0.
    pub const fn clock() -> Self {
        Self::new(PaintChannels {
            alpha: None,
            turn: None,
        })
    }

    /// Add an opacity range to an animation that already turns.
    ///
    /// # Panics
    ///
    /// Unless both ends are finite.
    #[track_caller]
    pub const fn with_alpha(mut self, from: f32, to: f32) -> Self {
        self.channels.alpha = Some(PaintRange::new(from, to));
        self
    }

    /// Add a rotation range to an animation that already fades.
    ///
    /// # Panics
    ///
    /// Unless both ends are finite.
    #[track_caller]
    pub const fn with_turn(mut self, from: f32, to: f32) -> Self {
        self.channels.turn = Some(PaintRange::new(from, to));
        self
    }

    /// Length of one pass. Default one second.
    pub const fn with_period(mut self, period: Duration) -> Self {
        self.timing.period = period;
        self
    }

    /// When the passes begin and how many run. By default they repeat from time zero.
    pub const fn with_repeat(mut self, repeat: PaintRepeat) -> Self {
        self.timing.repeat = repeat;
        self
    }

    /// Read the curve at `n` evenly spaced phases and wake only on those boundaries.
    pub const fn with_steps(mut self, n: NonZeroU32) -> Self {
        self.timing.steps = PaintSteps::Steps(n);
        self
    }

    /// Set the curve, a [`PaintCurve`] or an [`Easing`](crate::Easing); linear by default.
    pub fn with_curve(mut self, curve: impl Into<PaintCurve>) -> Self {
        self.curve = curve.into();
        self
    }

    /// Say what the motion tells the person; [`MotionRole::Decorative`] by default.
    pub const fn with_motion(mut self, motion: MotionRole) -> Self {
        self.motion = motion;
        self
    }

    /// This animation under reduced motion: `None` paints the shape as if unanimated. A
    /// decorative single pass holds its end at once ([`PaintRepeat::Held`]), its period kept for
    /// an effect's time; a decorative repeat goes; progress runs on.
    pub(crate) const fn reduced(self) -> Option<Self> {
        match (self.motion, self.timing.repeat) {
            (MotionRole::Essential, _) | (MotionRole::Decorative, PaintRepeat::Held) => Some(self),
            (MotionRole::Decorative, PaintRepeat::Once { .. }) => Some(Self {
                timing: PaintTiming {
                    period: self.timing.period,
                    repeat: PaintRepeat::Held,
                    steps: PaintSteps::Continuous,
                },
                ..self
            }),
            (MotionRole::Decorative, PaintRepeat::Forever { .. } | PaintRepeat::Settle { .. }) => {
                None
            }
        }
    }

    pub(crate) const fn drives_channel(self) -> bool {
        self.channels.alpha.is_some() || self.channels.turn.is_some()
    }

    #[inline]
    pub(crate) fn sample(self, now: Duration) -> PaintMod {
        let Some(phase) = self.timing.phase(now) else {
            return PaintMod::IDENTITY;
        };
        let t = self.curve.apply(phase as f32);
        let rotation = |range: PaintRange| {
            let radians = range.at(t) * TAU;
            if radians.is_finite() { radians } else { 0.0 }
        };
        PaintMod {
            alpha: self
                .channels
                .alpha
                .map_or(1.0, |range| domain::fraction(range.at(t))),
            rotation: self.channels.turn.map_or(0.0, rotation),
            time: (phase * self.timing.period.as_secs_f64()) as f32,
        }
    }

    /// Whether this turns the shape, so damage is the swept square rather than the recorded bbox.
    /// A constant turn counts.
    #[inline]
    pub(crate) const fn rotates(self) -> bool {
        self.channels.turn.is_some()
    }

    /// Earliest absolute time the sample changes, or `None` if never again.
    #[inline]
    pub(crate) fn next_wake(self, now: Duration) -> Option<Duration> {
        self.timing.next_wake(now)
    }
}

impl PaintTiming {
    /// Where in the curve `now` falls, or `None` once settled. Exact nanoseconds up to the one
    /// division, so a long run reads as precisely as the first pass.
    #[inline]
    fn phase(self, now: Duration) -> Option<f64> {
        let Some(started_at) = self.repeat.started_at() else {
            return Some(1.0);
        };
        let elapsed = now.saturating_sub(started_at);
        if matches!(self.repeat, PaintRepeat::Settle { after, .. } if elapsed >= after) {
            return None;
        }
        let once = matches!(self.repeat, PaintRepeat::Once { .. });
        if self.period.is_zero() {
            // A single pass holds its end from the start, a repeat its start.
            let ended = once && now >= started_at;
            return Some(if ended { 1.0 } else { 0.0 });
        }
        if let PaintSteps::Steps(n) = self.steps {
            let step = Step::of(self.period, n, elapsed);
            if once && step.pass >= 1 {
                return Some(1.0);
            }
            return Some(step.idx as f64 / f64::from(n.get()));
        }
        let (elapsed, period) = (elapsed.as_nanos(), self.period.as_nanos());
        if once && elapsed >= period {
            return Some(1.0);
        }
        Some((elapsed % period) as f64 / period as f64)
    }

    #[inline]
    const fn settles_at(self) -> Option<Duration> {
        match self.repeat {
            PaintRepeat::Once { started_at } => Some(started_at.saturating_add(self.period)),
            PaintRepeat::Forever { .. } => None,
            PaintRepeat::Settle { started_at, after } => Some(started_at.saturating_add(after)),
            // Settled before any time.
            PaintRepeat::Held => Some(Duration::ZERO),
        }
    }

    #[inline]
    fn next_wake(self, now: Duration) -> Option<Duration> {
        // Checked before the start: every settle but a held pass's falls at or after the start.
        let settles_at = self.settles_at();
        if settles_at.is_some_and(|at| now >= at) {
            return None;
        }
        let started_at = self.repeat.started_at()?;
        if now < started_at {
            return Some(started_at);
        }
        if self.period.is_zero() {
            // Every pass ends instantly; only the settle is left.
            return settles_at;
        }
        let wake = match self.steps {
            PaintSteps::Continuous => now,
            PaintSteps::Steps(n) => {
                let elapsed = now.checked_sub(started_at).unwrap();
                let step = Step::of(self.period, n, elapsed);
                let next = step.start_of_next(self.period, n);
                started_at.saturating_add(Duration::new(
                    u64::try_from(next / NANOS_PER_SEC).unwrap_or(u64::MAX),
                    u32::try_from(next % NANOS_PER_SEC).unwrap(),
                ))
            }
        };
        // A window that is not a whole number of steps ends between boundaries, so the settle caps
        // the wake.
        Some(settles_at.map_or(wake, |at| wake.min(at)))
    }
}

/// Which of the `n` steps of which pass a time `elapsed` past the start falls in, in exact
/// nanoseconds so the sample and the wake agree on every boundary. Step `idx` of a pass starts at
/// the first nanosecond whose share of the pass reaches `idx / n`.
#[derive(Clone, Copy, Debug)]
struct Step {
    pass: u128,
    idx: u128,
}

impl Step {
    fn of(period: Duration, n: NonZeroU32, elapsed: Duration) -> Self {
        let period = period.as_nanos();
        let elapsed = elapsed.as_nanos();
        Self {
            pass: elapsed / period,
            idx: elapsed % period * NonZeroU128::from(n).get() / period,
        }
    }

    /// Nanoseconds from the start to the first of the next step, the next pass's first step after
    /// the last one.
    fn start_of_next(self, period: Duration, n: NonZeroU32) -> u128 {
        let period = period.as_nanos();
        let n = NonZeroU128::from(n).get();
        self.pass * period + ((self.idx + 1) * period).div_ceil(n)
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::animation::motion_role::MotionRole;
    use crate::shape::paint_animation::PaintAnimation;
    use std::time::Duration;

    impl PaintAnimation {
        pub const fn period(self) -> Duration {
            self.timing.period
        }

        pub const fn motion(self) -> MotionRole {
            self.motion
        }

        pub const fn turns(self) -> bool {
            self.rotates()
        }
    }
}

#[cfg(test)]
mod tests;
