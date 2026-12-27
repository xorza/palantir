//! The per-node bitset column: sense, disabled, clip mode, key scope.

use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, bytemuck::NoUninit)]
pub(crate) struct NodeFlags {
    bits: u32,
}

impl NodeFlags {
    const SENSE_MASK: u32 = 0b11_1111;
    const DISABLED: u32 = 1 << 6;
    const CLIP_SHIFT: u32 = 7;
    const CLIP_MASK: u32 = 0b11 << Self::CLIP_SHIFT;
    const FOCUSABLE: u32 = 1 << 9;
    const SCOPE_SHIFT: u32 = 10;
    const SCOPE_MASK: u32 = 0x3ff << Self::SCOPE_SHIFT;
    /// Set when the node is *not* a Tab stop, so the zero default is one.
    const NOT_TAB_STOP: u32 = 1 << 20;
    /// The axis whose arrows move focus between stops inside the node: `0` none, `1 + Axis`.
    const ARROW_SHIFT: u32 = 21;
    const ARROW_MASK: u32 = 0b11 << Self::ARROW_SHIFT;
    /// The node's key scope is an overlay's claim on its layer, which cuts the planes below off.
    const BLOCKS_BELOW: u32 = 1 << 23;
    /// The widget takes the focus as its id first shows. Out of [`Self::ALL`]: the widget
    /// [takes](Self::take_autofocus) it as it resolves, so no node of a tree holds it.
    const AUTOFOCUS: u32 = 1 << 24;
    const ALL: u32 = Self::SENSE_MASK
        | Self::DISABLED
        | Self::CLIP_MASK
        | Self::FOCUSABLE
        | Self::SCOPE_MASK
        | Self::NOT_TAB_STOP
        | Self::ARROW_MASK
        | Self::BLOCKS_BELOW;
    pub(crate) const WIDTH: u32 = Self::ALL.bit_width();
    /// What a node that takes over another's slot takes from it ([`Self::adopt`]): whether the
    /// slot is disabled and whether it is a Tab stop.
    const ADOPTED: u32 = Self::DISABLED | Self::NOT_TAB_STOP;
    /// What such a node keeps of its own: how it senses, focuses, clips, scopes keys and moves
    /// focus by arrows.
    const OWN: u32 = Self::SENSE_MASK
        | Self::CLIP_MASK
        | Self::FOCUSABLE
        | Self::SCOPE_MASK
        | Self::ARROW_MASK
        | Self::BLOCKS_BELOW;

    #[inline]
    pub(crate) const fn bits(self) -> u32 {
        self.bits
    }

    #[inline]
    pub(crate) const fn sense(self) -> Sense {
        Sense::from_bits_truncate((self.bits & Self::SENSE_MASK) as u8)
    }

    #[inline]
    pub(crate) const fn is_disabled(self) -> bool {
        self.bits & Self::DISABLED != 0
    }

    #[inline]
    pub(crate) const fn clip_mode(self) -> ClipMode {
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

    /// The key classes this node's input scope takes; [`KeyFilter::NONE`] doubles as "not a
    /// scope", saving a presence flag.
    #[inline]
    pub(crate) const fn key_filter(self) -> KeyFilter {
        KeyFilter::from_bits_truncate(((self.bits & Self::SCOPE_MASK) >> Self::SCOPE_SHIFT) as u16)
    }

    #[inline]
    pub(crate) const fn blocks_below(self) -> bool {
        self.bits & Self::BLOCKS_BELOW != 0
    }

    #[inline]
    pub(crate) const fn set_blocks_below(&mut self, v: bool) {
        self.bits = (self.bits & !Self::BLOCKS_BELOW) | (if v { Self::BLOCKS_BELOW } else { 0 });
    }

    #[inline]
    pub(crate) const fn set_sense(&mut self, s: Sense) {
        self.bits = (self.bits & !Self::SENSE_MASK) | ((s.bits() as u32) & Self::SENSE_MASK);
    }

    #[inline]
    pub(crate) const fn set_disabled(&mut self, v: bool) {
        self.bits = (self.bits & !Self::DISABLED) | (if v { Self::DISABLED } else { 0 });
    }

    #[inline]
    pub(crate) const fn set_clip(&mut self, c: ClipMode) {
        self.bits = (self.bits & !Self::CLIP_MASK) | ((c as u32) << Self::CLIP_SHIFT);
    }

    #[inline]
    pub(crate) const fn set_focusable(&mut self, v: bool) {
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
    pub(crate) const fn set_arrow_focus(&mut self, axis: Option<Axis>) {
        let lane = match axis {
            None => 0,
            Some(axis) => 1 + axis as u32,
        };
        self.bits = (self.bits & !Self::ARROW_MASK) | (lane << Self::ARROW_SHIFT);
    }

    #[inline]
    pub(crate) const fn set_tab_stop(&mut self, v: bool) {
        self.bits = (self.bits & !Self::NOT_TAB_STOP) | (if v { 0 } else { Self::NOT_TAB_STOP });
    }

    #[inline]
    pub(crate) const fn set_autofocus(&mut self, v: bool) {
        self.bits = (self.bits & !Self::AUTOFOCUS) | (if v { Self::AUTOFOCUS } else { 0 });
    }

    /// Whether the widget takes the focus as its id first shows, asked once.
    #[inline]
    pub(crate) const fn take_autofocus(&mut self) -> bool {
        let taken = self.bits & Self::AUTOFOCUS != 0;
        self.set_autofocus(false);
        taken
    }

    #[inline]
    pub(crate) const fn adopt(&mut self, from: Self) {
        self.bits = (self.bits & !Self::ADOPTED) | (from.bits & Self::ADOPTED);
    }

    #[inline]
    pub(crate) const fn set_key_filter(&mut self, f: KeyFilter) {
        self.bits = (self.bits & !Self::SCOPE_MASK)
            | (((f.bits() as u32) << Self::SCOPE_SHIFT) & Self::SCOPE_MASK);
    }
}

const _: () = assert!(
    NodeFlags::ADOPTED & NodeFlags::OWN == 0
        && NodeFlags::ADOPTED | NodeFlags::OWN == NodeFlags::ALL,
    "every flag is adopted or kept, not both",
);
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
    "KeyFilter uses more than 10 bits",
);
