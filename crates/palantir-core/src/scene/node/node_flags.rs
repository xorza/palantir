//! The per-node bitset column: sense, disabled, clip mode, key scope.

use crate::primitives::input::claim::Claim;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;
use glam::BVec2;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, bytemuck::NoUninit)]
pub struct NodeFlags {
    bits: u32,
}

impl NodeFlags {
    const SENSE_MASK: u32 = 0b11_1111;
    const DISABLED: u32 = 1 << 6;
    const CLIP_SHIFT: u32 = 7;
    const CLIP_MASK: u32 = 0b11 << Self::CLIP_SHIFT;
    const FOCUSABLE: u32 = 1 << 9;
    const SCOPE_SHIFT: u32 = 10;
    const SCOPE_MASK: u32 = 0x1ff << Self::SCOPE_SHIFT;
    /// The scope names chords too, in [`Recorded::chords`](crate::scene::tree::recorded::Recorded).
    const HAS_CHORDS: u32 = 1 << 19;
    /// Set when the node is *not* a Tab stop, so the zero default is one.
    const NOT_TAB_STOP: u32 = 1 << 20;
    /// The axis whose arrows move focus between stops inside the node: `0` none, `1 + Axis`.
    const ARROW_SHIFT: u32 = 21;
    const ARROW_MASK: u32 = 0b11 << Self::ARROW_SHIFT;
    /// What the node's key scope claims from the planes below: a [`Claim`].
    const CLAIM_SHIFT: u32 = 23;
    const CLAIM_MASK: u32 = 0b11 << Self::CLAIM_SHIFT;
    /// The widget settled which scroll it takes, so an ask adds no wheel.
    const SCROLL_LIMITED: u32 = 1 << 25;
    /// The axes the widget pans, X then Y: on this node, or on the body split off it, where the
    /// input stays with the frame.
    const PANS_SHIFT: u32 = 26;
    const PANS_MASK: u32 = 0b11 << Self::PANS_SHIFT;
    const ALL: u32 = Self::SENSE_MASK
        | Self::DISABLED
        | Self::CLIP_MASK
        | Self::FOCUSABLE
        | Self::SCOPE_MASK
        | Self::HAS_CHORDS
        | Self::NOT_TAB_STOP
        | Self::ARROW_MASK
        | Self::CLAIM_MASK
        | Self::SCROLL_LIMITED
        | Self::PANS_MASK;
    pub(crate) const WIDTH: u32 = Self::ALL.bit_width();

    #[inline]
    pub(crate) const fn bits(self) -> u32 {
        self.bits
    }

    #[inline]
    pub const fn sense(self) -> Sense {
        Sense::from_bits_truncate((self.bits & Self::SENSE_MASK) as u8)
    }

    #[inline]
    pub const fn is_disabled(self) -> bool {
        self.bits & Self::DISABLED != 0
    }

    #[inline]
    pub const fn clip_mode(self) -> ClipMode {
        match (self.bits & Self::CLIP_MASK) >> Self::CLIP_SHIFT {
            0 => ClipMode::None,
            1 => ClipMode::Rect,
            2 => ClipMode::Rounded,
            _ => unreachable!(),
        }
    }

    #[inline]
    pub(crate) const fn is_focusable(self) -> bool {
        self.bits & Self::FOCUSABLE != 0
    }

    #[inline]
    pub(crate) const fn is_tab_stop(self) -> bool {
        self.bits & Self::NOT_TAB_STOP == 0
    }

    /// The key classes this node's input scope takes. A node with none of them and no
    /// [chords](Self::has_chords) is no scope.
    #[inline]
    pub(crate) const fn key_filter(self) -> KeyFilter {
        KeyFilter::from_bits_truncate(((self.bits & Self::SCOPE_MASK) >> Self::SCOPE_SHIFT) as u16)
    }

    #[inline]
    pub(crate) const fn has_chords(self) -> bool {
        self.bits & Self::HAS_CHORDS != 0
    }

    #[inline]
    pub(crate) const fn set_has_chords(&mut self, v: bool) {
        self.bits = (self.bits & !Self::HAS_CHORDS) | (if v { Self::HAS_CHORDS } else { 0 });
    }

    #[inline]
    pub(crate) const fn claim(self) -> Claim {
        match (self.bits & Self::CLAIM_MASK) >> Self::CLAIM_SHIFT {
            0 => Claim::None,
            1 => Claim::Keys,
            2 => Claim::KeysAndFocus,
            _ => unreachable!(),
        }
    }

    #[inline]
    pub const fn set_claim(&mut self, claim: Claim) {
        self.bits = (self.bits & !Self::CLAIM_MASK) | ((claim as u32) << Self::CLAIM_SHIFT);
    }

    #[inline]
    pub const fn set_sense(&mut self, s: Sense) {
        self.bits = (self.bits & !Self::SENSE_MASK) | ((s.bits() as u32) & Self::SENSE_MASK);
    }

    /// Keep of the scroll sensed the part in `to` alone, whatever [`Self::ask_sense`] asks later.
    pub(crate) const fn limit_scroll(&mut self, to: Sense) {
        self.set_sense(self.sense().difference(Sense::SCROLL.difference(to)));
        self.bits |= Self::SCROLL_LIMITED;
    }

    #[inline]
    pub(crate) const fn set_pans(&mut self, axes: BVec2) {
        let bits = (axes.x as u32) | ((axes.y as u32) << 1);
        self.bits = (self.bits & !Self::PANS_MASK) | (bits << Self::PANS_SHIFT);
    }

    /// The scroll axes the widget moves along by key: those it pans and takes the wheel on, so a
    /// viewport with no room along one leaves both to what is around it.
    #[inline]
    pub(crate) const fn key_scroll(self) -> Sense {
        let pans = (self.bits & Self::PANS_MASK) >> Self::PANS_SHIFT;
        let sense = self.sense();
        let mut axes = Sense::NONE;
        axes.set(
            Sense::SCROLL_X,
            pans & 0b01 != 0 && sense.contains(Sense::SCROLL_X),
        );
        axes.set(
            Sense::SCROLL_Y,
            pans & 0b10 != 0 && sense.contains(Sense::SCROLL_Y),
        );
        axes
    }

    /// Sense what a row or an overlay asks of the widget too. One that senses some of
    /// [`Sense::WHEEL`], or limited its scroll, already said which part it takes, and gets no more
    /// of it.
    pub(crate) const fn ask_sense(&mut self, ask: Sense) {
        let chose_wheel =
            self.bits & Self::SCROLL_LIMITED != 0 || self.sense().intersects(Sense::WHEEL);
        let ask = if chose_wheel {
            ask.difference(Sense::WHEEL)
        } else {
            ask
        };
        self.set_sense(self.sense().union(ask));
    }

    #[inline]
    pub const fn set_disabled(&mut self, v: bool) {
        self.bits = (self.bits & !Self::DISABLED) | (if v { Self::DISABLED } else { 0 });
    }

    #[inline]
    pub(crate) const fn set_clip(&mut self, c: ClipMode) {
        self.bits = (self.bits & !Self::CLIP_MASK) | ((c as u32) << Self::CLIP_SHIFT);
    }

    #[inline]
    pub const fn set_focusable(&mut self, v: bool) {
        self.bits = (self.bits & !Self::FOCUSABLE) | (if v { Self::FOCUSABLE } else { 0 });
    }

    #[inline]
    pub(crate) const fn arrow_focus(self) -> Option<Axis> {
        match (self.bits & Self::ARROW_MASK) >> Self::ARROW_SHIFT {
            0 => None,
            1 => Some(Axis::X),
            2 => Some(Axis::Y),
            _ => unreachable!(),
        }
    }

    #[inline]
    pub const fn set_arrow_focus(&mut self, axis: Option<Axis>) {
        let lane = match axis {
            None => 0,
            Some(axis) => 1 + axis as u32,
        };
        self.bits = (self.bits & !Self::ARROW_MASK) | (lane << Self::ARROW_SHIFT);
    }

    #[inline]
    pub const fn set_tab_stop(&mut self, v: bool) {
        self.bits = (self.bits & !Self::NOT_TAB_STOP) | (if v { 0 } else { Self::NOT_TAB_STOP });
    }

    #[inline]
    pub const fn set_key_filter(&mut self, f: KeyFilter) {
        self.bits = (self.bits & !Self::SCOPE_MASK)
            | (((f.bits() as u32) << Self::SCOPE_SHIFT) & Self::SCOPE_MASK);
    }
}

const _: () = assert!(
    (ClipMode::Rounded as u32) <= (NodeFlags::CLIP_MASK >> NodeFlags::CLIP_SHIFT),
    "ClipMode discriminant exceeds 2 bits",
);
const _: () = assert!(
    Sense::ALL.bits() as u32 <= NodeFlags::SENSE_MASK,
    "Sense uses more than 6 bits",
);
const _: () = assert!(
    ((KeyFilter::ALL.bits() as u32) << NodeFlags::SCOPE_SHIFT) <= NodeFlags::SCOPE_MASK,
    "KeyFilter uses more than 9 bits",
);
