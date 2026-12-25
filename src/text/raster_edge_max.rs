//! [`RasterEdgeMax`]: how large a glyph's raster its caller has room for.

/// The longest edge of a raster its caller has room for, in pixels, by what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RasterEdgeMax {
    pub(crate) mask: u32,
    pub(crate) color: u32,
}

impl RasterEdgeMax {
    /// For a caller with an atlas of its own, whose pages this crate does not know: a mask of it
    /// is 64 MiB.
    pub(crate) const FOREIGN: Self = Self {
        mask: 8192,
        color: 8192,
    };
}
