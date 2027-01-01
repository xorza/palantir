//! [`ThemeTransition`]: the blend a window shows while its theme moves to a new one.

use crate::animation::phase::{Phase, PhaseEnd};
use crate::theme::part_slot::PartSlot;
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::theme::theme_set::ThemeSet;

/// A window's theme transition: the blend while one runs, under the spec of the theme it heads for.
///
/// Driven by the change, not by a compare: a frame with no run pays nothing. Refused: a theme
/// row in the `AnimationMap`, which would compare a whole theme every frame.
#[derive(Debug, Default)]
pub(crate) struct ThemeTransition {
    run: Option<ThemeRun>,
    /// A finished run's blend, which the next run writes into, so only a window's first run
    /// allocates.
    spare: Option<Box<Blend>>,
}

/// One run: how far it is, over the blend it shows.
#[derive(Debug)]
struct ThemeRun {
    phase: Phase,
    blend: Box<Blend>,
}

/// The themes of a run, which all hold the same parts in one order.
#[derive(Debug)]
struct Blend {
    /// Where the run started, and where it heads: what a change is compared with to know a turn.
    from: ThemeSet,
    to: ThemeSet,
    /// Both ends, their text axes shared once a run, in buffers of the blend's own.
    shared_from: ThemeSet,
    shared_to: ThemeSet,
    /// The blend of the shared ends at the run's phase.
    shown: ThemeSet,
    /// What sharing the axes writes through.
    axes: Vec<TextStyleOverrides>,
}

impl Blend {
    fn new(start: &ThemeSet) -> Self {
        let empty = ThemeSet::new(start.base().clone());
        Self {
            from: empty.clone(),
            to: empty.clone(),
            shared_from: empty.clone(),
            shared_to: empty.clone(),
            shown: empty,
            axes: Vec::new(),
        }
    }

    /// Show `from`, and blend from it to `to`.
    fn start(&mut self, from: &ThemeSet, to: &ThemeSet) {
        self.shown.fill(from);
        self.from.share(from);
        self.shared_from.fill(from);
        self.aim(to);
    }

    /// Blend from what is shown to `to`. No theme is where this run started, so its start is the
    /// shared end itself, let go of first for that one to be written.
    fn restart(&mut self, to: &ThemeSet) {
        self.from.release();
        self.shared_from.fill(&self.shown);
        self.aim(to);
        self.from.share(&self.shared_from);
    }

    /// Head for `to` from the shared start.
    fn aim(&mut self, to: &ThemeSet) {
        self.to.share(to);
        self.shared_to.fill(to);
        ThemeSet::share_text_axes(&mut self.shared_from, &mut self.shared_to, &mut self.axes);
    }
}

impl ThemeTransition {
    /// The blend this frame shows, while a run is on.
    #[inline]
    pub(crate) fn shown(&self) -> Option<&ThemeSet> {
        self.run.as_ref().map(|run| &run.blend.shown)
    }

    /// The window's target moved from `old` to `new`, and the change animates. With no run, one
    /// starts at `old`. A run heading for one of its own ends turns to `new` by the row rules; a
    /// third theme starts a new run from the blend shown now, from rest.
    pub(crate) fn follow(&mut self, old: &ThemeSet, new: &ThemeSet) {
        let spec = new.base().transition;
        debug_assert!(
            !spec.is_instant(),
            "a change animates only under a moving spec"
        );
        match &mut self.run {
            None => {
                let mut blend = self
                    .spare
                    .take()
                    .unwrap_or_else(|| Box::new(Blend::new(old)));
                blend.start(old, new);
                self.run = Some(ThemeRun {
                    phase: Phase::start(spec),
                    blend,
                });
            }
            Some(run) if *new == run.blend.from => run.phase.turn(PhaseEnd::Start, spec),
            Some(run) if *new == run.blend.to => run.phase.turn(PhaseEnd::End, spec),
            Some(run) => {
                run.blend.restart(new);
                run.phase = Phase::start(spec);
            }
        }
    }

    /// Take up `slot`, the target's, of a part no theme of the run holds. Both ends take it, so the
    /// run shows it as it will stand: the window never showed it otherwise.
    pub(crate) fn learn(&mut self, slot: &PartSlot) {
        if let Some(run) = &mut self.run {
            let blend = &mut *run.blend;
            for end in [&mut blend.from, &mut blend.to] {
                end.push(slot.clone());
            }
            for own in [
                &mut blend.shared_from,
                &mut blend.shared_to,
                &mut blend.shown,
            ] {
                own.push(slot.copied());
            }
        }
    }

    /// End a run where it heads; returns whether one ran.
    pub(crate) fn snap(&mut self) -> bool {
        match self.run.take() {
            Some(ThemeRun { mut blend, .. }) => {
                blend.from.release();
                blend.to.release();
                self.spare = Some(blend);
                true
            }
            None => false,
        }
    }

    /// Move a run `dt` seconds on toward `target`, the theme the window shows at rest. Returns
    /// whether the shown theme changed. A spring's swing past an end shows the end, as a theme
    /// past one could hold a negative length, which a widget refuses.
    pub(crate) fn advance(&mut self, dt: f32, target: &ThemeSet) -> bool {
        let Some(run) = &mut self.run else {
            return false;
        };
        if dt == 0.0 {
            return false;
        }
        let step = run.phase.advance(dt);
        let blend = &mut *run.blend;
        if step.settled {
            let end = match step.value {
                0.0 => &blend.from,
                _ => &blend.to,
            };
            debug_assert!(
                end == target,
                "a run lands on the theme the window shows at rest"
            );
            self.snap();
            return true;
        }
        blend.shown.blend(
            &blend.shared_from,
            &blend.shared_to,
            step.value.clamp(0.0, 1.0),
        );
        true
    }
}
