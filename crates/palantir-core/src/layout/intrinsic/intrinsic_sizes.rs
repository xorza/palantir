//! The content sizes of one node.

use std::iter;

use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_range::IntrinsicRange;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::{LenReq, SLOT_COUNT};

/// The least and the most a node takes along each axis; NaN for one no query asked for.
#[derive(Copy, Clone, Debug)]
pub struct IntrinsicSizes([f32; SLOT_COUNT]);

impl IntrinsicSizes {
    pub(crate) const UNKNOWN: Self = Self([f32::NAN; SLOT_COUNT]);
    pub(crate) const ZERO: Self = Self([0.0; SLOT_COUNT]);

    #[inline]
    pub const fn get(&self, axis: Axis, req: LenReq) -> f32 {
        self.0[req.slot(axis)]
    }

    #[inline]
    pub(crate) const fn set(&mut self, axis: Axis, req: LenReq, value: f32) {
        self.0[req.slot(axis)] = value;
    }

    #[inline]
    pub(crate) const fn range(&self, axis: Axis) -> IntrinsicRange {
        IntrinsicRange {
            min: self.get(axis, LenReq::MinContent),
            max: self.get(axis, LenReq::MaxContent),
        }
    }

    /// A bit for each [`LenReq::slot`] no query asked for.
    #[inline]
    pub(crate) const fn unknown_slots(&self) -> u8 {
        let [a, b, c, d] = self.0;
        a.is_nan() as u8
            | ((b.is_nan() as u8) << 1)
            | ((c.is_nan() as u8) << 2)
            | ((d.is_nan() as u8) << 3)
    }

    /// Takes what `query` asks for from `other`.
    #[inline]
    pub(crate) fn take(&mut self, query: IntrinsicQuery, other: &Self) {
        for (axis, req) in query.sizes() {
            self.set(axis, req, other.get(axis, req));
        }
    }

    /// Zeroes the sizes `keep` refuses.
    pub(crate) fn clear_unless(&mut self, keep: impl Fn(Axis, LenReq) -> bool) {
        for (axis, req) in IntrinsicQuery::ALL.sizes() {
            if !keep(axis, req) {
                self.set(axis, req, 0.0);
            }
        }
    }

    /// Takes what is unknown here from `other`.
    #[inline]
    pub(crate) fn fill_from(&mut self, other: &Self) {
        for (size, other) in iter::zip(&mut self.0, other.0) {
            if size.is_nan() {
                *size = other;
            }
        }
    }
}
