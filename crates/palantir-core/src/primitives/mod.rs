//! The value vocabulary every other layer is written in (math, packed encodings, color, geometry,
//! brushes, layout, text, identity, effects, paint). Below every layer but
//! `common`: nothing here reaches up into animation, scene, layout or renderer.

pub(crate) mod brush;
pub(crate) mod color;
pub(crate) mod effect;
pub(crate) mod file;
pub(crate) mod geometry;
pub(crate) mod identity;
pub(crate) mod input;
pub(crate) mod layout;
pub(crate) mod math;
pub(crate) mod packed;
pub(crate) mod paint;
pub(crate) mod preference;
pub(crate) mod reduction;
pub(crate) mod text;
pub(crate) mod value_check;
