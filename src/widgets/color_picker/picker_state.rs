//! What the picker keeps between frames, and the rule deciding which control's write reaches the
//! bound color.

use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::ColorModel;
use crate::widget_core::value_response::ValueResponse;
use crate::widgets::color_picker::history::History;

#[derive(Debug, Default)]
pub(super) struct PickerState {
    pub(super) coords: ColorCoords,
    /// The color this picker last wrote or seeded from. Any other value in the
    /// binding is an outside edit and re-seeds the axes.
    written: Option<RgbaF32>,
    pub(super) settled: Settled,
    /// What a live gesture has written and no commit settled yet.
    working: Option<Settled>,
    pub(super) held: Option<SurfaceWrite>,
    pub(super) history: History,
}

/// A color and the axes that made it. [`PickerState::settled`] is what the last frame with no
/// gesture left: what a commit is a change from, and what a canceled channel edit restores.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Settled {
    pub(super) color: RgbaF32,
    coords: ColorCoords,
}

impl Settled {
    /// The axes read in `model`: the ones that made the color in their own model, and the color's
    /// in another, as a color outside theirs has other ones there.
    fn coords_in(&self, model: ColorModel) -> ColorCoords {
        if model == self.coords.model() {
            self.coords
        } else {
            ColorCoords::from_color(self.color, model, self.coords.hue())
        }
    }
}

/// The part of the color a surface owns, at what a press or a key wrote there.
#[derive(Clone, Copy, Debug)]
pub(super) enum SurfacePart {
    /// The field: the saturation and value of these axes.
    Field(ColorCoords),
    Hue(f32),
    Alpha(f32),
}

/// One surface's write. [`PickerState::held`] keeps the one of the pass a value's editor ended in,
/// as its commit is of the color before the press, and the next pass applies it.
#[derive(Clone, Copy, Debug)]
pub(super) struct SurfaceWrite {
    part: Option<SurfacePart>,
    committed: bool,
    /// [`Writes::remember`].
    remember: bool,
}

impl SurfaceWrite {
    /// `part` is what the surface holds after `edit`.
    const fn of(edit: &ValueResponse, part: SurfacePart) -> Self {
        let released = edit.response.left.released();
        Self {
            part: if edit.changed { Some(part) } else { None },
            // Also a release where the surface stands as the press found it: the press may have
            // begun over an editor's commit. `apply` compares the color with the settled one.
            committed: edit.committed || released,
            remember: released,
        }
    }
}

impl PickerState {
    /// What the panel goes on from where `bound` is the settled color though a live gesture wrote
    /// another, as for a caller that adopts a color only on the commit.
    fn resumed(&self, bound: RgbaF32) -> Option<Settled> {
        self.working
            .filter(|_| self.written != Some(bound) && bound == self.settled.color)
    }

    /// The settled axes, read in the model the panel shows.
    pub(super) fn settled_coords(&self) -> ColorCoords {
        self.settled.coords_in(self.coords.model())
    }

    /// What the frame starts from: the axes of `bound`, read in `model`, or a live gesture's color
    /// and axes, put into `bound`, where a caller that adopts a color only on the commit put the
    /// settled one back. An outside edit moves the axes; the picker's own writes do not come back
    /// through here, which lets black keep its hue.
    pub(super) fn begin(&mut self, bound: &mut RgbaF32, model: ColorModel) -> Writes {
        let resumed = self.resumed(*bound);
        if let Some(working) = resumed {
            *bound = working.color;
            self.coords = working.coords;
        } else if self.written != Some(*bound) {
            if self.written.is_none() || *bound != self.settled.color {
                self.settled = Settled {
                    color: *bound,
                    coords: ColorCoords::from_color(*bound, model, self.coords.hue()),
                };
            }
            self.coords = self.settled.coords;
            self.written = Some(*bound);
        }
        if self.coords.model() != model {
            self.coords = ColorCoords::from_color(*bound, model, self.coords.hue());
        }
        Writes::new(self.coords, bound.a, resumed.is_some())
    }

    /// Fold the frame's `writes` into `bound`, rebuilding only the part the moved control owns.
    /// Axes that moved and still make the same color, as a hue does over black or gray, leave it
    /// alone, as the conversion gives a gray back an ulp off, and the settled axes give the settled
    /// color, which may lie outside the model. A resumed gesture that ends with no commit leaves
    /// the settled color its caller kept. Returns whether the frame commits: a commit is of a color
    /// that left the settled one.
    pub(super) fn finish(&mut self, bound: &mut RgbaF32, writes: Writes) -> bool {
        let next = if writes.resumed && !writes.live && !writes.committed {
            self.coords = self.settled_coords();
            self.settled.color
        } else if let Some(exact) = writes.exact {
            exact
        } else if writes.axes && self.coords == self.settled_coords() {
            self.settled.color.with_alpha(writes.alpha)
        } else if writes.axes && self.coords.to_color() != writes.from.to_color() {
            self.coords.to_color().with_alpha(writes.alpha)
        } else if writes.alpha_moved {
            bound.with_alpha(writes.alpha)
        } else if writes.reverted && !writes.axes {
            self.coords = self.settled_coords();
            self.settled.color
        } else {
            *bound
        };
        if next != *bound {
            *bound = next;
            if writes.exact.is_some() {
                let settled = self.settled.color.with_alpha(next.a);
                self.coords = if next == settled {
                    self.settled_coords()
                } else {
                    ColorCoords::from_color(next, self.coords.model(), self.coords.hue())
                };
            }
        }
        if let Some(model) = writes.model {
            self.coords = ColorCoords::from_color(*bound, model, self.coords.hue());
        }
        self.written = Some(*bound);
        let committed = writes.committed && *bound != self.settled.color;
        if committed && writes.remember {
            self.history.push(*bound);
        }
        // Without a commit too: axes that moved under one color settle, so black keeps the hue it
        // was given, and so does what a gesture left that ended with the panel disabled or closed.
        let now = Settled {
            color: *bound,
            coords: self.coords,
        };
        if committed || !writes.live {
            self.settled = now;
            self.working = None;
        } else {
            self.working = Some(now);
        }
        committed
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Writes {
    /// The axes the frame began at.
    from: ColorCoords,
    /// The frame goes on from a live gesture's color though its caller put the settled one back.
    resumed: bool,
    /// The field, the hue bar, or the H / S / V values moved.
    pub(super) axes: bool,
    pub(super) alpha: f32,
    /// The alpha bar or the opacity value moved.
    pub(super) alpha_moved: bool,
    /// The hex field, an RGB value or a swatch named a color outright.
    pub(super) exact: Option<RgbaF32>,
    /// The switch picked another model.
    pub(super) model: Option<ColorModel>,
    pub(super) committed: bool,
    /// A pick the history keeps: a released pointer gesture, a committed typed value, a swatch
    /// click. Not a keyboard nudge, which would fill the row with near-identical shades.
    pub(super) remember: bool,
    /// A channel's editor closed without a commit.
    reverted: bool,
    /// A gesture goes on past this frame: a surface or a channel is held, or a channel's editor is
    /// open.
    live: bool,
}

impl Writes {
    const fn new(from: ColorCoords, alpha: f32, resumed: bool) -> Self {
        Self {
            from,
            resumed,
            axes: false,
            alpha,
            alpha_moved: false,
            exact: None,
            model: None,
            committed: false,
            remember: false,
            reverted: false,
            live: false,
        }
    }

    /// A pointer surface's pass, whose write waits in `held` while an editor `ends`.
    pub(super) const fn surface(
        &mut self,
        state: &mut PickerState,
        ends: bool,
        edit: &ValueResponse,
        part: SurfacePart,
    ) {
        let write = SurfaceWrite::of(edit, part);
        if !ends {
            self.live |= edit.response.left.held();
            self.write(state, write);
        } else if write.part.is_some() {
            state.held = Some(write);
        }
    }

    pub(super) const fn write(&mut self, state: &mut PickerState, write: SurfaceWrite) {
        let coords = &mut state.coords;
        match write.part {
            Some(SurfacePart::Field(at)) => {
                *coords = coords
                    .with_saturation(at.saturation())
                    .with_value(at.value());
                self.axes = true;
            }
            Some(SurfacePart::Hue(hue)) => {
                *coords = coords.with_hue(hue);
                self.axes = true;
            }
            Some(SurfacePart::Alpha(alpha)) => {
                self.alpha = alpha;
                self.alpha_moved = true;
            }
            None => {}
        }
        self.committed |= write.committed;
        self.remember |= write.remember;
    }

    pub(super) const fn typed(&mut self, cell: &CellWrite) {
        self.committed |= cell.edit.committed;
        self.remember |= cell.edit.committed && cell.pick;
        self.reverted |= cell.reverted;
        self.live |= cell.live;
    }
}

/// A channel value's frame: what it reported, and whether a commit in it is a pick the history
/// keeps, a scrub's release or the editor's commit, rather than a key's nudge on the chip.
#[derive(Clone, Copy, Debug)]
pub(super) struct CellWrite {
    pub(super) edit: ValueResponse,
    pub(super) pick: bool,
    /// The editor closed in this frame without a commit. The number it put back is the rounded one
    /// it opened on, so the color comes from [`Settled`] instead.
    pub(super) reverted: bool,
    /// The chip is held, or its editor is open after the show.
    pub(super) live: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::color::srgba_u8::SrgbaU8;

    /// A live drag takes blue to another hue and back, the opacity with it: the axes the settled
    /// blue has give that very blue at the new opacity, though the axes' own color is not it. The
    /// caller that keeps the settled color until the commit goes on from the drag's, and one that
    /// lets it end with no commit keeps the settled one.
    #[test]
    fn axes_brought_back_give_the_settled_color() {
        let blue = RgbaF32::from_srgba8(SrgbaU8::rgb(0, 0, 255));
        let mut state = PickerState::default();
        let mut bound = blue;
        let mut writes = state.begin(&mut bound, ColorModel::Okhsv);
        let settled = state.coords;
        assert_ne!(settled.to_color(), blue, "outside the model");
        state.coords = settled.with_hue(0.25);
        (writes.axes, writes.live) = (true, true);
        assert!(!state.finish(&mut bound, writes));
        let dragged = state.coords.to_color();
        assert_eq!(bound, dragged);

        bound = blue;
        let mut writes = state.begin(&mut bound, ColorModel::Okhsv);
        assert!(writes.resumed);
        assert_eq!(bound, dragged);
        state.coords = settled;
        (writes.axes, writes.live) = (true, true);
        writes.alpha = 0.5;
        assert!(!state.finish(&mut bound, writes));
        assert_eq!(bound, blue.with_alpha(0.5));

        bound = blue;
        let writes = state.begin(&mut bound, ColorModel::Okhsv);
        assert_eq!(bound, blue.with_alpha(0.5));
        assert!(!state.finish(&mut bound, writes));
        assert_eq!(bound, blue);
        assert_eq!(state.coords, settled);
    }
}
