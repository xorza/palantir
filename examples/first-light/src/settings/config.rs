//! [`Config`]: what the mount keeps, its plan for a night included.

/// What the light passes on its way to the sensor.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Filter {
    /// Clear: all the light at once, for the detail.
    Luminance,
    Red,
    Green,
    Blue,
}

impl Filter {
    /// In the order a plan runs them.
    pub(crate) const ALL: [Self; 4] = [Self::Luminance, Self::Red, Self::Green, Self::Blue];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Luminance => "Luminance",
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Blue => "Blue",
        }
    }
}

/// A run of exposures through one filter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Run {
    pub(crate) exposure_s: u16,
    pub(crate) frames: u16,
}

/// The runs of a night, one after another in the order of [`Filter::ALL`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Plan([Run; Filter::ALL.len()]);

impl Plan {
    pub(crate) const fn run(&self, filter: Filter) -> Run {
        self.0[filter as usize]
    }

    const fn run_mut(&mut self, filter: Filter) -> &mut Run {
        &mut self.0[filter as usize]
    }

    /// All its frames.
    pub(crate) fn frames(&self) -> u16 {
        self.0.iter().map(|run| run.frames).sum()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Config {
    pub(crate) name: String,
    pub(crate) latitude_deg: f64,
    /// The mount shoots nothing lower than this.
    pub(crate) horizon_deg: f32,
    /// Whether it parks, its guider still, while the target is too low.
    pub(crate) parks: bool,
    pub(crate) plan: Plan,
}

impl Default for Config {
    fn default() -> Self {
        let color = Run {
            exposure_s: 180,
            frames: 20,
        };
        let luminance = Run {
            exposure_s: 300,
            frames: 40,
        };
        Self {
            name: String::from("West pier"),
            latitude_deg: 48.2,
            horizon_deg: 15.0,
            parks: true,
            plan: Plan([luminance, color, color, color]),
        }
    }
}

/// A setting and the value it takes.
#[derive(Clone, Debug, PartialEq)]
pub enum ConfigChange {
    Name(String),
    Latitude(f64),
    Horizon(f32),
    Parks(bool),
    /// In seconds.
    Exposure(Filter, u16),
    Frames(Filter, u16),
}

impl Config {
    pub(crate) fn is_named(&self) -> bool {
        !self.name.trim().is_empty()
    }

    pub(crate) fn set(&mut self, change: ConfigChange) {
        match change {
            ConfigChange::Name(name) => self.name = name,
            ConfigChange::Latitude(latitude) => self.latitude_deg = latitude,
            ConfigChange::Horizon(horizon) => self.horizon_deg = horizon,
            ConfigChange::Parks(parks) => self.parks = parks,
            ConfigChange::Exposure(filter, seconds) => {
                self.plan.run_mut(filter).exposure_s = seconds;
            }
            ConfigChange::Frames(filter, frames) => self.plan.run_mut(filter).frames = frames,
        }
    }

    /// How many settings differ from `other`'s.
    pub(super) fn changes(&self, other: &Self) -> usize {
        let mount = [
            self.name != other.name,
            self.latitude_deg != other.latitude_deg,
            self.horizon_deg != other.horizon_deg,
            self.parks != other.parks,
        ];
        let plan = Filter::ALL.into_iter().flat_map(|filter| {
            let (run, other) = (self.plan.run(filter), other.plan.run(filter));
            [
                run.exposure_s != other.exposure_s,
                run.frames != other.frames,
            ]
        });
        mount
            .into_iter()
            .chain(plan)
            .filter(|&differs| differs)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::config::{Config, ConfigChange, Filter, Plan, Run};

    /// Whether a change took in a config.
    type Took = fn(&Config) -> bool;

    /// Each change sets its own setting and no other: alone it is one change of the stock ones, and
    /// all of them make the whole of `set`.
    #[test]
    fn each_change_sets_its_own_setting() {
        let stock = Config::default();
        assert_eq!(stock.changes(&stock), 0);
        let run = |exposure_s, frames| Run { exposure_s, frames };
        let set = Config {
            name: String::from("Dome"),
            latitude_deg: -12.5,
            horizon_deg: 20.0,
            parks: false,
            plan: Plan([run(301, 41), run(182, 22), run(183, 23), run(184, 24)]),
        };
        assert_eq!(set.changes(&stock), 12, "each differs from the stock one");
        assert_eq!(set.plan.frames(), 110);
        let mut all = stock.clone();
        let each: [(ConfigChange, Took); 12] = [
            (ConfigChange::Name(String::from("Dome")), |c| {
                c.name == "Dome"
            }),
            (ConfigChange::Latitude(-12.5), |c| c.latitude_deg == -12.5),
            (ConfigChange::Horizon(20.0), |c| c.horizon_deg == 20.0),
            (ConfigChange::Parks(false), |c| !c.parks),
            (ConfigChange::Exposure(Filter::Luminance, 301), |c| {
                c.plan.0[0].exposure_s == 301
            }),
            (ConfigChange::Frames(Filter::Luminance, 41), |c| {
                c.plan.0[0].frames == 41
            }),
            (ConfigChange::Exposure(Filter::Red, 182), |c| {
                c.plan.0[1].exposure_s == 182
            }),
            (ConfigChange::Frames(Filter::Red, 22), |c| {
                c.plan.0[1].frames == 22
            }),
            (ConfigChange::Exposure(Filter::Green, 183), |c| {
                c.plan.0[2].exposure_s == 183
            }),
            (ConfigChange::Frames(Filter::Green, 23), |c| {
                c.plan.0[2].frames == 23
            }),
            (ConfigChange::Exposure(Filter::Blue, 184), |c| {
                c.plan.0[3].exposure_s == 184
            }),
            (ConfigChange::Frames(Filter::Blue, 24), |c| {
                c.plan.0[3].frames == 24
            }),
        ];
        for (change, took) in each {
            let mut one = stock.clone();
            one.set(change.clone());
            assert!(took(&one), "{change:?}");
            assert_eq!(one.changes(&stock), 1, "{change:?}");
            all.set(change);
        }
        assert_eq!(all, set);
    }
}
