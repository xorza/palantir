//! [`AxisSizing`]: how a node is sized along one axis.

use crate::primitives::layout::sizing::Sizing;
use crate::primitives::math::domain;

/// How a node is sized along one axis: the size and its two bounds, each `None` until set, so a
/// widget layers its defaults under what its caller set on that axis alone.
///
/// The writers own every check an authored bound owes, and hold the minimum at or under the
/// maximum: a caller's minimum wins, as in CSS and WPF.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxisSizing {
    pub size: Option<Sizing>,
    min: Option<f32>,
    max: Option<f32>,
}

impl AxisSizing {
    /// Sets the lower bound. A smaller maximum is raised to it.
    ///
    /// # Panics
    ///
    /// Panics unless `value` is a *length*.
    #[inline]
    #[track_caller]
    pub(crate) const fn set_min(&mut self, value: f32) {
        self.min = Some(domain::length(value));
        if let Some(max) = self.max {
            self.max = Some(max.max(value));
        }
    }

    /// Sets the upper bound; one below an already-set minimum is raised to it.
    ///
    /// # Panics
    ///
    /// Panics unless `value` is an *extent*; positive infinity is unbounded.
    #[inline]
    #[track_caller]
    pub(crate) const fn set_max(&mut self, value: f32) {
        self.max = Some(domain::extent(value).max(self.min_or_zero()));
    }

    /// Fills the size where the caller stayed silent. Named `fill_`, not `default_`, which
    /// [`ConfigureDefaults`](crate::widget_core::configure::ConfigureDefaults) owns.
    #[inline]
    pub(crate) const fn fill_size(&mut self, value: Sizing) {
        if self.size.is_none() {
            self.size = Some(value);
        }
    }

    /// Fills the lower bound where the caller stayed silent. It yields to a maximum the caller set:
    /// a themed minimum above it is clamped down.
    ///
    /// # Panics
    ///
    /// As [`Self::set_min`], whether or not the caller set the bound.
    #[inline]
    #[track_caller]
    pub(crate) const fn fill_min(&mut self, value: f32) {
        let value = domain::length(value);
        if self.min.is_none() {
            self.min = Some(value.min(self.max_or_inf()));
        }
    }

    /// Mirror of [`Self::fill_min`]: a themed maximum below an authored minimum is raised.
    ///
    /// # Panics
    ///
    /// As [`Self::set_max`], whether or not the caller set the bound.
    #[inline]
    #[track_caller]
    pub(crate) const fn fill_max(&mut self, value: f32) {
        let value = domain::extent(value);
        if self.max.is_none() {
            self.set_max(value);
        }
    }

    #[inline]
    pub(crate) const fn min(self) -> Option<f32> {
        self.min
    }

    #[inline]
    pub(crate) const fn max(self) -> Option<f32> {
        self.max
    }

    #[inline]
    pub(super) const fn min_or_zero(self) -> f32 {
        match self.min {
            Some(min) => min,
            None => 0.0,
        }
    }

    #[inline]
    pub(super) const fn max_or_inf(self) -> f32 {
        match self.max {
            Some(max) => max,
            None => f32::INFINITY,
        }
    }

    /// How the body of a split node is sized, behind a frame sized as this is: it hugs where the
    /// frame does and stretches over what that gets, fills it elsewhere, and is no larger than the
    /// frame may be, which it would else overflow at its floor.
    pub(super) fn behind(self) -> Self {
        let size = self.size.unwrap_or_default();
        let max = match size.fixed_value() {
            Some(fixed) => fixed.clamp(self.min_or_zero(), self.max_or_inf()),
            None => self.max_or_inf(),
        };
        Self {
            size: Some(if size.is_hug() {
                Sizing::HUG
            } else {
                Sizing::FILL
            }),
            min: None,
            max: (max != f32::INFINITY).then_some(max),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::internals::panic_probe;
    use crate::primitives::layout::sizing::Sizing;
    use crate::primitives::math::domain;
    use crate::scene::node::axis_sizing::AxisSizing;

    /// A caller's bounds in either order: the minimum wins over a smaller maximum, as in CSS, and
    /// one inside the other stays as it was set.
    #[test]
    fn a_minimum_raises_a_smaller_maximum() {
        for (min, max, want_max) in [
            (10.0, 30.0, 30.0),
            (10.0, 10.0, 10.0),
            (280.0, 240.0, 280.0),
            (11.0, f32::INFINITY, f32::INFINITY),
        ] {
            let mut min_first = AxisSizing::default();
            min_first.set_min(min);
            min_first.set_max(max);
            let mut max_first = AxisSizing::default();
            max_first.set_max(max);
            max_first.set_min(min);
            assert_eq!(min_first, max_first, "{min} and {max} in either order");
            assert_eq!(
                (min_first.min(), min_first.max()),
                (Some(min), Some(want_max))
            );
        }
    }

    /// A default fills what the caller left unset and yields to the other bound the caller set: a
    /// themed minimum above it is clamped down, a themed maximum below it raised.
    #[test]
    fn a_default_yields_to_what_the_caller_set() {
        // Modal: stock min width 280 under an authored max of 240.
        let mut capped = AxisSizing::default();
        capped.set_max(240.0);
        capped.fill_min(280.0);
        assert_eq!((capped.min(), capped.max()), (Some(240.0), Some(240.0)));

        // Tooltip: stock max width 280 under an authored min of 300.
        let mut floored = AxisSizing::default();
        floored.set_min(300.0);
        floored.fill_max(280.0);
        assert_eq!((floored.min(), floored.max()), (Some(300.0), Some(300.0)));

        // A default inside the authored bound is taken as it is.
        let mut free = AxisSizing::default();
        free.set_max(500.0);
        free.fill_min(280.0);
        free.fill_size(Sizing::FILL);
        assert_eq!((free.min(), free.max()), (Some(280.0), Some(500.0)));
        assert_eq!(free.size, Some(Sizing::FILL));

        // What is set stays, an explicit zero and an explicit hug among it.
        let mut set = AxisSizing {
            size: Some(Sizing::HUG),
            ..AxisSizing::default()
        };
        set.set_min(0.0);
        set.set_max(50.0);
        let whole = set;
        set.fill_size(Sizing::FILL);
        set.fill_min(10.0);
        set.fill_max(200.0);
        assert_eq!(set, whole);
    }

    /// A bad bound panics as it is set, and a bad default also where the caller set the bound.
    #[test]
    fn each_writer_checks_its_bound() {
        type Case = (&'static str, fn(&mut AxisSizing));
        let cases: [Case; 8] = [
            (domain::LENGTH_RULE, |axis| axis.set_min(f32::INFINITY)),
            (domain::LENGTH_RULE, |axis| axis.set_min(f32::NAN)),
            (domain::LENGTH_RULE, |axis| axis.set_min(-1.0)),
            (domain::EXTENT_RULE, |axis| axis.set_max(f32::NAN)),
            (domain::EXTENT_RULE, |axis| axis.set_max(-1.0)),
            (domain::EXTENT_RULE, |axis| axis.set_max(f32::NEG_INFINITY)),
            (domain::LENGTH_RULE, |axis| axis.fill_min(f32::NAN)),
            (domain::EXTENT_RULE, |axis| axis.fill_max(f32::NAN)),
        ];
        for (rule, write) in cases {
            panic_probe::assert_panics_with(rule, || write(&mut AxisSizing::default()));
            panic_probe::assert_panics_with(rule, || {
                let mut set = AxisSizing::default();
                set.set_min(1.0);
                set.set_max(2.0);
                write(&mut set);
            });
        }
    }
}
