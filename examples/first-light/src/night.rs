//! [`Night`]: how far into the night it is, and what the sky and the mount do by then under the
//! settings the mount keeps.

use std::iter;
use std::ops::RangeInclusive;
use std::time::Duration;

use crate::settings::config::{Config, Filter};

/// The night's length in hours, from [`START_H`] in the evening.
pub(crate) const HOURS: f32 = 8.0;
const START_H: f32 = 21.0;

/// Degrees the sky turns in an hour, a sidereal day being 23.9345 h.
const SKY_DEG_PER_H: f64 = 360.0 / 23.9345;
/// M 31's.
const DECLINATION_DEG: f64 = 41.27;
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

/// M 31's height over the horizon of a latitude: `sin a = sin φ sin δ + cos φ cos δ cos H`.
pub(crate) fn altitude_deg(latitude_deg: f64, at: f32) -> f32 {
    let hour_angle = (f64::from(at - TRANSIT_H) * SKY_DEG_PER_H).to_radians();
    let (latitude, declination) = (latitude_deg.to_radians(), DECLINATION_DEG.to_radians());
    let sine =
        latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour_angle.cos();
    #[expect(clippy::cast_possible_truncation, reason = "a chart's precision")]
    let degrees = sine.clamp(-1.0, 1.0).asin().to_degrees() as f32;
    degrees
}

/// The hours of the night M 31 stands no lower than the mount's limit, `None` where it never does.
/// The altitude's formula solved for the hour angle `H`; the target rises and sets once a night, as
/// one is a third of a day.
pub(crate) fn clear(config: &Config) -> Option<RangeInclusive<f32>> {
    let latitude = config.latitude_deg.to_radians();
    let declination = DECLINATION_DEG.to_radians();
    let limit = f64::from(config.horizon_deg).to_radians();
    let cosine =
        (limit.sin() - latitude.sin() * declination.sin()) / (latitude.cos() * declination.cos());
    // Past 1 it never comes up to the limit; under −1 it never goes down to it, and half a day
    // each way covers the night.
    if cosine > 1.0 {
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "an hour of the night")]
    let half = (cosine.max(-1.0).acos().to_degrees() / SKY_DEG_PER_H) as f32;
    let (rise, set) = ((TRANSIT_H - half).max(0.0), (TRANSIT_H + half).min(HOURS));
    (rise <= set).then_some(rise..=set)
}

/// The hours the guider follows its star: all of them, but for a mount that parks while the target
/// is too low.
fn guided(config: &Config) -> Option<RangeInclusive<f32>> {
    if config.parks {
        clear(config)
    } else {
        Some(0.0..=HOURS)
    }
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

/// Whether the guider follows its star at `at`.
pub(crate) fn is_guided(config: &Config, at: f32) -> bool {
    guided(config).is_some_and(|hours| hours.contains(&at))
}

/// The points of the guider's record from `back` before the last one by `at` up to it, those made
/// while the mount guided.
pub(crate) fn guide_points(
    config: &Config,
    at: f32,
    back: u32,
) -> impl Iterator<Item = u32> + Clone {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a point's index, whole and positive"
    )]
    let last = (at * 3600.0 / GUIDE_STEP_S).floor() as u32;
    let guided = guided(config);
    (last.saturating_sub(back)..=last).filter(move |&idx| {
        #[expect(clippy::cast_precision_loss, reason = "a night holds 1440 points")]
        let hour = idx as f32 * GUIDE_STEP_S / 3600.0;
        guided.as_ref().is_some_and(|hours| hours.contains(&hour))
    })
}

/// The root of the mean square of the strays at `points`, `None` for no point.
pub(crate) fn rms(points: impl Iterator<Item = u32>) -> Option<f32> {
    let mut squares = 0.0;
    let mut count = 0.0;
    for idx in points {
        let stray = stray(idx);
        squares += stray.ra * stray.ra + stray.dec * stray.dec;
        count += 1.0;
    }
    (count > 0.0).then(|| (squares / count).sqrt())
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

/// The frames of each filter taken by some hour.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Taken([u16; Filter::ALL.len()]);

impl Taken {
    pub(crate) const fn of(self, filter: Filter) -> u16 {
        self.0[filter as usize]
    }

    pub(crate) fn all(self) -> u16 {
        self.0.iter().sum()
    }
}

/// How long the mount takes to find its target at nightfall, and what each exposure takes to read
/// out.
const FIRST_S: f32 = 600.0;
const READOUT_S: f32 = 10.0;

/// The frames of `config`'s plan and the hour each ends, while the target is clear. The filters take
/// turns, the one that has the least of its run first, so there is color early in the night, and
/// some of each if clouds come.
pub(crate) fn frames(config: &Config) -> impl Iterator<Item = (Filter, f32)> {
    let clear = clear(config);
    let mut taken = Taken::default();
    let mut end_s = clear
        .as_ref()
        .map_or(0.0, |clear| (clear.start() * 3600.0).max(FIRST_S));
    iter::from_fn(move || {
        let run = |filter| config.plan.run(filter);
        let share = |filter| f32::from(taken.of(filter)) / f32::from(run(filter).frames);
        let filter = Filter::ALL
            .into_iter()
            .filter(|&filter| taken.of(filter) < run(filter).frames)
            .min_by(|&a, &b| share(a).total_cmp(&share(b)))?;
        end_s += f32::from(run(filter).exposure_s) + READOUT_S;
        taken.0[filter as usize] += 1;
        let end = end_s / 3600.0;
        (end <= *clear.as_ref()?.end()).then_some((filter, end))
    })
}

/// The frames taken `at` hours into the night.
pub(crate) fn taken(config: &Config, at: f32) -> Taken {
    let mut taken = Taken::default();
    for (filter, _) in frames(config).take_while(|&(_, end)| end <= at) {
        taken.0[filter as usize] += 1;
    }
    taken
}

/// The seconds of light each filter's frames hold together.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Gathered([u32; Filter::ALL.len()]);

impl Gathered {
    pub(crate) const fn seconds(self, filter: Filter) -> u32 {
        self.0[filter as usize]
    }

    pub(crate) fn seconds_all(self) -> u32 {
        self.0.iter().sum()
    }
}

/// The light in the frames [`taken`] by `at`.
pub(crate) fn gathered(config: &Config, at: f32) -> Gathered {
    let taken = taken(config, at);
    Gathered(
        Filter::ALL.map(|filter| {
            u32::from(taken.of(filter)) * u32::from(config.plan.run(filter).exposure_s)
        }),
    )
}

/// How much of a plan the night has room for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Fit {
    /// The plan asks for no frame.
    Unplanned,
    /// No frame is taken before the target sinks, or it never clears the limit.
    Nothing,
    Some {
        fitting: u16,
        planned: u16,
    },
    All(u16),
}

impl Fit {
    pub(crate) fn of(config: &Config) -> Self {
        let planned = config.plan.frames();
        match taken(config, HOURS).all() {
            _ if planned == 0 => Self::Unplanned,
            0 => Self::Nothing,
            fitting if fitting < planned => Self::Some { fitting, planned },
            _ => Self::All(planned),
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::night::Gathered;
    use crate::settings::config::Filter;

    impl Gathered {
        pub(crate) const fn of(seconds: [u32; Filter::ALL.len()]) -> Self {
            Self(seconds)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::night::{
        Clock, Fit, Gathered, HOURS, Night, TRANSIT_H, Taken, altitude_deg, clear, gathered,
        guide_points, guided, jitter, rms, seeing, stray, taken,
    };
    use crate::settings::config::{Config, ConfigChange, Filter};

    fn at_latitude(latitude_deg: f64, horizon_deg: f32) -> Config {
        Config {
            latitude_deg,
            horizon_deg,
            ..Config::default()
        }
    }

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
        let high = |at| altitude_deg(48.2, at);
        assert!((high(TRANSIT_H) - 83.07).abs() < 1e-4);
        for off in [0.5, 1.0, 2.0] {
            let (before, after) = (high(TRANSIT_H - off), high(TRANSIT_H + off));
            assert!((before - after).abs() < 1e-3, "{before} {after}");
            assert!(after < 83.0);
        }
        // From the pole it circles at its declination.
        for at in [0.0, TRANSIT_H, HOURS] {
            assert!((altitude_deg(90.0, at) - 41.27).abs() < 1e-4);
        }
    }

    /// The target stands at the limit at both ends of the clear hours that lie inside the night, and
    /// they stand as far from its transit; it is clear all night where it never comes down to the
    /// limit, and never where its highest, `90 − 41.27 − 10 = 38.73` degrees at 10° south, is under
    /// it.
    #[test]
    fn the_target_is_clear_between_its_two_passes_of_the_limit() {
        let config = at_latitude(48.2, 60.0);
        let hours = clear(&config).unwrap();
        for end in [*hours.start(), *hours.end()] {
            if end > 0.0 {
                assert!((altitude_deg(48.2, end) - 60.0).abs() < 1e-3, "{end}");
            }
        }
        // cos H = (sin 60° − sin 48.2° sin 41.27°) / (cos 48.2° cos 41.27°) = 0.747047, H = 41.6642°,
        // 2.77000 h: up before nightfall, down at 7/3 + 2.77 h.
        assert_eq!(*hours.start(), 0.0);
        assert!((hours.end() - 5.10333).abs() < 1e-3, "{}", hours.end());

        // From the far south it rises after nightfall and sets before dawn, as long each way.
        let hours = clear(&at_latitude(-10.0, 30.0)).unwrap();
        assert!(*hours.start() > 0.0);
        assert!((hours.start() + hours.end() - 2.0 * TRANSIT_H).abs() < 1e-5);

        assert_eq!(clear(&at_latitude(48.2, 15.0)), Some(0.0..=HOURS));
        assert_eq!(clear(&at_latitude(90.0, 41.0)), Some(0.0..=HOURS));
        assert_eq!(clear(&at_latitude(90.0, 42.0)), None);
        assert!(clear(&at_latitude(-10.0, 38.7)).is_some());
        assert_eq!(clear(&at_latitude(-10.0, 38.8)), None);
        assert_eq!(clear(&at_latitude(-60.0, 0.0)), None);
    }

    /// A mount that parks guides while its target is clear, one that does not all night.
    #[test]
    fn a_mount_that_parks_rests_its_guider() {
        let parks = at_latitude(48.2, 60.0);
        assert_eq!(guided(&parks), clear(&parks));
        let stays = Config {
            parks: false,
            ..parks
        };
        assert_eq!(guided(&stays), Some(0.0..=HOURS));
        assert_eq!(guided(&at_latitude(-60.0, 15.0)), None);
    }

    /// The record holds the points made while the mount guided: the last ones by the hour, those
    /// before the target sank at 5.10333 h, point 918.6, and in the seconds between its rise and the
    /// next point none, which has no mean.
    #[test]
    fn a_parked_mount_makes_no_guide_points() {
        let points = |config: &Config, at, back| guide_points(config, at, back).collect::<Vec<_>>();
        let low = at_latitude(48.2, 60.0);
        assert_eq!(points(&low, 0.0, 3), [0]);
        assert_eq!(points(&low, 1.0, 3), [177, 178, 179, 180]);
        // The last is 919, made after the target sank.
        assert_eq!(points(&low, 5.111, 3), [916, 917, 918]);
        assert_eq!(points(&low, 6.0, 3), [0_u32; 0]);

        let south = at_latitude(-10.0, 30.0);
        let rise = *clear(&south).unwrap().start();
        assert_eq!(points(&south, rise, 3), [0_u32; 0]);
        assert_eq!(rms(guide_points(&south, rise, 3)), None);
        assert_eq!(points(&south, rise + 20.0 / 3600.0, 3).len(), 1);

        let one = stray(7);
        let mean = rms([7].into_iter()).unwrap();
        assert!((mean - one.ra.hypot(one.dec)).abs() < 1e-6, "{mean}");
    }

    /// The first frame starts at 600 s. A turn is L R G B L, as the luminance has twice the frames:
    /// 310 s for each of its two and 190 s for a color, 1190 s in all. So L ends at 910 s, R at 1100,
    /// the first turn at 1790, and the twentieth at 24,400, before dawn.
    #[test]
    fn the_filters_take_turns() {
        let config = Config::default();
        let at = |seconds: f32| taken(&config, seconds / 3600.0);
        assert_eq!(at(0.0), Taken([0; 4]));
        assert_eq!(at(909.0), Taken([0; 4]));
        assert_eq!(at(911.0), Taken([1, 0, 0, 0]));
        assert_eq!(at(1101.0), Taken([1, 1, 0, 0]));
        assert_eq!(at(1791.0), Taken([2, 1, 1, 1]));
        // Ten turns by 12,500 s, then L by 12,810 and R by 13,000.
        assert_eq!(at(13_001.0), Taken([21, 11, 10, 10]));
        assert_eq!(
            gathered(&config, 13_001.0 / 3600.0),
            Gathered([6300, 1980, 1800, 1800])
        );
        assert_eq!(at(24_399.0), Taken([39, 20, 20, 20]));
        let end = taken(&config, HOURS);
        assert_eq!(end, Taken([40, 20, 20, 20]));
        assert_eq!(end.all(), config.plan.frames());
    }

    /// Under a limit of 60° the target sets 5.10333 h in, 18,372 s: 14 turns by 17,260 s, then L, R, G
    /// and B by 18,140, and the next L would end at 18,450. From a latitude where it never clears the
    /// limit no frame is taken.
    #[test]
    fn no_frame_is_taken_under_the_limit() {
        let low = at_latitude(48.2, 60.0);
        // 18,000 s, before the last B.
        assert_eq!(taken(&low, 5.0), Taken([29, 15, 15, 14]));
        assert_eq!(taken(&low, HOURS), Taken([29, 15, 15, 15]));
        assert_eq!(taken(&at_latitude(-60.0, 15.0), HOURS), Taken::default());
    }

    /// The stock plan fits; under a limit of 60° 74 of it, as above; none from the far south.
    #[test]
    fn a_plan_fits_as_far_as_the_night_goes() {
        assert_eq!(Fit::of(&Config::default()), Fit::All(100));
        assert_eq!(
            Fit::of(&at_latitude(48.2, 60.0)),
            Fit::Some {
                fitting: 74,
                planned: 100
            }
        );
        assert_eq!(Fit::of(&at_latitude(-60.0, 15.0)), Fit::Nothing);
        let mut idle = Config::default();
        for filter in Filter::ALL {
            idle.set(ConfigChange::Frames(filter, 0));
        }
        assert_eq!(Fit::of(&idle), Fit::Unplanned);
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
