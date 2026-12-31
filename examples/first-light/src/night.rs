//! [`Night`]: how far into the night it is, and the sky and the mount as functions of that.

use std::time::Duration;

/// The night's length in hours, from [`START_H`] in the evening.
pub(crate) const HOURS: f32 = 8.0;
const START_H: f32 = 21.0;

/// Degrees the sky turns in an hour, a sidereal day being 23.9345 h.
const SKY_DEG_PER_H: f32 = 360.0 / 23.9345;
/// M 31's declination, and the telescope's latitude.
const DECLINATION_DEG: f32 = 41.27;
const LATITUDE_DEG: f32 = 48.2;
/// When M 31 stands highest.
pub(crate) const TRANSIT_H: f32 = 7.0 / 3.0;

/// The seconds between two points of the guider's record.
pub(crate) const GUIDE_STEP_S: f32 = 20.0;

/// What a person does at the night.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NightAction {
    /// Play it, or stop it.
    Toggle,
    /// Go to this hour, and stop there.
    Seek(f32),
}

#[derive(Debug)]
pub(crate) struct Night {
    /// Hours into the night.
    at: f32,
    /// The last frame's time while the night plays.
    plays: Option<Duration>,
}

impl Default for Night {
    fn default() -> Self {
        Self {
            at: 4.5,
            plays: None,
        }
    }
}

impl Night {
    /// Hours of the night a second plays.
    const HOURS_PER_S: f32 = 0.5;

    pub(crate) const fn at(&self) -> f32 {
        self.at
    }

    pub(crate) const fn is_playing(&self) -> bool {
        self.plays.is_some()
    }

    pub(crate) fn update(&mut self, action: NightAction, now: Duration) {
        match action {
            NightAction::Toggle => self.toggle(now),
            NightAction::Seek(at) => self.seek(at),
        }
    }

    fn toggle(&mut self, now: Duration) {
        if self.plays.take().is_none() {
            if self.at >= HOURS {
                self.at = 0.0;
            }
            self.plays = Some(now);
        }
    }

    /// Move the clock to `now`, if it runs; it stops at dawn.
    pub(crate) fn advance(&mut self, now: Duration) {
        let Some(last) = self.plays else {
            return;
        };
        let passed = now.saturating_sub(last).as_secs_f32();
        self.at = (self.at + passed * Self::HOURS_PER_S).min(HOURS);
        self.plays = (self.at < HOURS).then_some(now);
    }

    /// Go to `at` and stop there.
    const fn seek(&mut self, at: f32) {
        self.at = at.clamp(0.0, HOURS);
        self.plays = None;
    }
}

/// The clock at `at` hours into the night.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Clock {
    pub(crate) hour: u16,
    pub(crate) minute: u16,
}

impl Clock {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the minutes of a night, whole and positive"
    )]
    pub(crate) fn at(at: f32) -> Self {
        let minutes = ((START_H + at) * 60.0).round() as u16;
        Self {
            hour: minutes / 60 % 24,
            minute: minutes % 60,
        }
    }
}

/// M 31's height over the horizon in degrees: `sin a = sin φ sin δ + cos φ cos δ cos H`.
pub(crate) fn altitude_deg(at: f32) -> f32 {
    let hour_angle = ((at - TRANSIT_H) * SKY_DEG_PER_H).to_radians();
    let (latitude, declination) = (LATITUDE_DEG.to_radians(), DECLINATION_DEG.to_radians());
    let sine =
        latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour_angle.cos();
    sine.asin().to_degrees()
}

/// How wide the air smears a star, in arcseconds.
pub(crate) fn seeing(at: f32) -> f32 {
    let slow = 0.3 * (0.9 * at + 0.8).sin() + 0.12 * (2.9 * at).sin();
    let minutes = at * 60.0;
    1.6 + slow + 0.07 * (0.31 * minutes).sin() * (0.043 * minutes).cos()
}

/// How far the mount strays from its star at one point of the record, in arcseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stray {
    pub(crate) ra: f32,
    pub(crate) dec: f32,
}

/// The point `idx` of the guider's record. The worm that turns the mount errs once in 8 minutes,
/// along right ascension alone.
pub(crate) fn stray(idx: u32) -> Stray {
    #[expect(clippy::cast_precision_loss, reason = "a night holds 1440 points")]
    let worm = 0.35 * (idx as f32 * GUIDE_STEP_S / 480.0 * std::f32::consts::TAU).sin();
    Stray {
        ra: worm + 0.35 * jitter(2 * idx),
        dec: 0.45 * jitter(2 * idx + 1),
    }
}

/// A value of −1 to 1 that looks random and is the same each time: the finalizer of MurmurHash3.
fn jitter(seed: u32) -> f32 {
    let mut bits = seed.wrapping_add(1);
    bits = (bits ^ (bits >> 16)).wrapping_mul(0x85eb_ca6b);
    bits = (bits ^ (bits >> 13)).wrapping_mul(0xc2b2_ae35);
    bits ^= bits >> 16;
    #[expect(clippy::cast_precision_loss, reason = "a value for a chart")]
    let unit = bits as f32 / u32::MAX as f32;
    2.0 * unit - 1.0
}

/// A run of exposures through one filter.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub(crate) filter: &'static str,
    pub(crate) exposure_s: u16,
    pub(crate) frames: u16,
}

/// The night's plan, one run after another.
pub(crate) const PLAN: [Run; 4] = [
    run("Luminance", 300, 40),
    run("Red", 180, 20),
    run("Green", 180, 20),
    run("Blue", 180, 20),
];
pub(crate) const FRAMES: u16 = PLAN[0].frames + PLAN[1].frames + PLAN[2].frames + PLAN[3].frames;

/// The first exposure's start, and what each takes to read out.
const FIRST_S: f32 = 600.0;
const READOUT_S: f32 = 10.0;

const fn run(filter: &'static str, exposure_s: u16, frames: u16) -> Run {
    Run {
        filter,
        exposure_s,
        frames,
    }
}

/// How many frames of each run are taken `at` hours into the night.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a count held to the run's own"
)]
pub(crate) fn taken(at: f32) -> [u16; PLAN.len()] {
    let mut left = at * 3600.0 - FIRST_S;
    PLAN.map(|run| {
        let each = f32::from(run.exposure_s) + READOUT_S;
        let done = (left / each).floor().clamp(0.0, f32::from(run.frames)) as u16;
        left -= f32::from(run.frames) * each;
        done
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::night::{
        Clock, FRAMES, HOURS, Night, TRANSIT_H, altitude_deg, jitter, seeing, taken,
    };

    /// 21:00 at the start, 23:20 at 7/3 h, midnight at 3 h, 05:00 at the end.
    #[test]
    fn the_clock_runs_from_nine_to_five() {
        let clock = |hour, minute| Clock { hour, minute };
        assert_eq!(Clock::at(0.0), clock(21, 0));
        assert_eq!(Clock::at(TRANSIT_H), clock(23, 20));
        assert_eq!(Clock::at(3.0), clock(0, 0));
        assert_eq!(Clock::at(HOURS), clock(5, 0));
    }

    /// At its highest M 31 stands `90 − 48.2 + 41.27 = 83.07` degrees up, and it stands as high as
    /// long before that as after.
    #[test]
    fn m_31_is_highest_at_its_transit() {
        // An arcsine near 1 loses half of f32's digits, about 0.02 degrees here.
        assert!((altitude_deg(TRANSIT_H) - 83.07).abs() < 0.02);
        for off in [0.5, 1.0, 2.0] {
            let (before, after) = (altitude_deg(TRANSIT_H - off), altitude_deg(TRANSIT_H + off));
            assert!((before - after).abs() < 1e-3, "{before} {after}");
            assert!(after < 83.0);
        }
    }

    /// The first run starts at 600 s and takes 310 s a frame: none by 909 s, one by 911 s, its 40 by
    /// 13,000 s; red, at 190 s a frame, has one by 13,191 s. The plan ends by 24,400 s, before dawn.
    #[test]
    fn the_plan_runs_in_order() {
        let at = |seconds: f32| taken(seconds / 3600.0);
        assert_eq!(at(0.0), [0; 4]);
        assert_eq!(at(909.0), [0; 4]);
        assert_eq!(at(911.0), [1, 0, 0, 0]);
        assert_eq!(at(13_001.0), [40, 0, 0, 0]);
        assert_eq!(at(13_191.0), [40, 1, 0, 0]);
        let end = taken(HOURS);
        assert_eq!(end, [40, 20, 20, 20]);
        assert_eq!(end.iter().sum::<u16>(), FRAMES);
    }

    /// The charts' fixed scales hold every value of the night.
    #[test]
    fn the_night_stays_on_its_charts() {
        for step in 0..=480_u16 {
            let value = seeing(f32::from(step) / 60.0);
            assert!((1.0..=2.2).contains(&value), "{value}");
        }
        for seed in 0..3000 {
            assert!((-1.0..=1.0).contains(&jitter(seed)));
        }
        assert_ne!(jitter(0), jitter(1));
    }

    /// Half an hour of the night a second: from 4.5 h, two seconds bring 5.5 h; it stops at 8 h
    /// sharp, and played again it starts over.
    #[test]
    fn the_clock_plays_to_dawn_and_starts_over() {
        let seconds = Duration::from_secs;
        let mut state = Night::default();
        state.advance(seconds(9));
        assert_eq!(state.at, 4.5, "it stands until it plays");
        state.toggle(seconds(10));
        state.advance(seconds(12));
        assert_eq!(state.at, 5.5);
        state.advance(seconds(20));
        assert_eq!(state.at, HOURS);
        assert_eq!(state.plays, None);
        state.toggle(seconds(21));
        assert_eq!(state.at, 0.0);
        state.toggle(seconds(22));
        assert_eq!(state.plays, None, "a second press stops it");
    }
}
