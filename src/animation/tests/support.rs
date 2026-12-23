//! The one-widget harness an animation test drives, and the reads it asserts on.

use crate::animation::animation_row::{AnimationRow, MotionRow};
use crate::animation::animation_slot::AnimationSlot;
use crate::animation::animation_spec::AnimationSpec;
use crate::animation::easing::Easing;
use crate::animation::spring::Spring;
use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::math::animatable::Animatable;
use crate::primitives::math::libm_ext::Libm;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use glam::UVec2;
use std::time::Duration;

const SURFACE: UVec2 = UVec2::new(100, 100);

pub(super) const SLOT: AnimationSlot = AnimationSlot::new("test");

pub(super) fn widget_id(s: &'static str) -> WidgetId {
    WidgetId::from_hash(s)
}

#[derive(Debug)]
pub(super) struct DurationMotionState<'a, T> {
    /// From the target to the segment's start, in motion space.
    pub(super) start_offset: &'a T,
    pub(super) elapsed: f32,
}

pub(super) fn duration_motion<T: Animatable>(row: &AnimationRow<T>) -> DurationMotionState<'_, T> {
    let MotionRow::Duration {
        start_offset,
        elapsed,
        ..
    } = row.motion.as_deref().expect("a run in flight")
    else {
        panic!("expected duration motion state");
    };
    DurationMotionState {
        start_offset,
        elapsed: *elapsed,
    }
}

pub(super) fn spring_velocity<T: Animatable>(row: &AnimationRow<T>) -> &T {
    let MotionRow::Spring { velocity, .. } = row.motion.as_deref().expect("a run in flight") else {
        panic!("expected spring motion state");
    };
    velocity
}

/// Pre-records the widget so its state row exists; per-frame bodies re-record it so the state
/// survives sweeps.
#[derive(Debug)]
pub(super) struct AnimationUi {
    pub(super) h: Harness,
    pub(super) id: WidgetId,
}

pub(super) fn setup_animation_ui(salt: &'static str) -> AnimationUi {
    let mut h = Harness::builder(SURFACE)
        .mono()
        .frame_dt(Duration::from_millis(16))
        .build();
    let id = widget_id(salt);
    h.frame(|ui| {
        Block::new().id(id).show(ui);
    });
    AnimationUi { h, id }
}

/// A spring released from rest `distance` from its target, judged settled inside `eps`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Release {
    pub(super) spring: Spring,
    pub(super) distance: f64,
    pub(super) eps: f64,
}

impl Release {
    /// The first step inside the settle bound `x² + v²/k < eps²`, from the `f64` closed form
    /// `x(t) = e^(-h·t)(C + h·S)`, `v(t) = -k·e^(-h·t)·S` (`h = c/2`, `(C, S)` per
    /// `SpringTransition`). Step `n` lasts `dt_of(n)`.
    pub(super) fn settle_step(self, dt_of: impl Fn(u32) -> f32) -> u32 {
        let Self {
            spring,
            distance,
            eps,
        } = self;
        let stiffness = f64::from(spring.stiffness);
        let h = f64::from(spring.damping) / 2.0;
        let psi_squared = h * h - stiffness;
        let mut t = 0.0;
        #[expect(
            clippy::maybe_infinite_iter,
            reason = "every caller passes a damped spring, and a damped spring settles"
        )]
        (1..)
            .find(|&n| {
                t += f64::from(dt_of(n));
                let (c, s) = if psi_squared < 0.0 {
                    let omega = (-psi_squared).sqrt();
                    ((omega * t).libm_cos(), (omega * t).libm_sin() / omega)
                } else if psi_squared == 0.0 {
                    (1.0, t)
                } else {
                    let psi = psi_squared.sqrt();
                    ((psi * t).libm_cosh(), (psi * t).libm_sinh() / psi)
                };
                let decay = (-h * t).libm_exp();
                let x = distance * decay * (c + h * s);
                let v = distance * stiffness * decay * s;
                x * x + v * v / stiffness < eps * eps
            })
            .unwrap()
    }
}

pub(super) fn linear_100ms() -> AnimationSpec {
    AnimationSpec::duration(Duration::from_millis(100), Easing::Linear)
}
