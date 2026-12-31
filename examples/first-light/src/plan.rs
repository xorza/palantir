//! [`Plan`]: how many frames a night takes through each filter, and how long each looks.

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
    /// In the order they take turns.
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

/// The frames through one filter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Run {
    pub(crate) exposure_s: u16,
    pub(crate) frames: u16,
}

/// The runs of a night, which take turns.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Plan([Run; Filter::ALL.len()]);

impl Default for Plan {
    fn default() -> Self {
        let color = Run {
            exposure_s: 180,
            frames: 20,
        };
        let luminance = Run {
            exposure_s: 300,
            frames: 40,
        };
        Self([luminance, color, color, color])
    }
}

impl Plan {
    pub(crate) const fn run(&self, filter: Filter) -> Run {
        self.0[filter as usize]
    }

    /// This plan with `run` through `filter`.
    pub(crate) const fn with_run(mut self, filter: Filter, run: Run) -> Self {
        self.0[filter as usize] = run;
        self
    }

    /// All its frames.
    pub(crate) fn frames(&self) -> u16 {
        self.0.iter().map(|run| run.frames).sum()
    }
}

#[cfg(test)]
mod tests {
    use crate::plan::{Filter, Plan, Run};

    /// A new run takes the place of its filter's and of no other: 20 frames more than 100.
    #[test]
    fn a_run_replaces_its_own() {
        let stock = Plan::default();
        assert_eq!(stock.frames(), 100);
        let run = Run {
            exposure_s: 90,
            frames: 40,
        };
        for filter in [Filter::Red, Filter::Green, Filter::Blue] {
            let plan = stock.with_run(filter, run);
            assert_eq!(plan.frames(), 120);
            for other in Filter::ALL {
                let want = if other == filter {
                    run
                } else {
                    stock.run(other)
                };
                assert_eq!(plan.run(other), want);
            }
        }
    }
}
