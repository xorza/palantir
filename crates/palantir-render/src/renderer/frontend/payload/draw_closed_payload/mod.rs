//! A paint over a closed shape, as one draw: [`DrawClosedPayload`], generic over the paint its
//! family draws, a fill, an image or an effect.

pub(crate) mod closed_effect;
pub(crate) mod closed_fill;
pub(crate) mod closed_image;

use palantir_core::parts::PlacedClosed;

/// `paint` over `geometry` in the logical frame. One type for every closed paint, generic over the
/// paint rather than an enum of them, as a fill draw would carry an effect's bytes. Refused: a
/// payload per paint that holds its own shape, as each did.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawClosedPayload<P> {
    pub geometry: PlacedClosed,
    pub paint: P,
}
