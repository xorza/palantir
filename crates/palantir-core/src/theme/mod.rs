//! The theme bundle every widget styles from: one submodule per widget theme, over the shared
//! [`palette`], [`text_style`], [`text_style_overrides`] and [`look`] vocabulary.
//!
//! Plain look data: it knows no `Widget` or `Ui`, and `Widget::wear` applies a look.

pub(crate) mod base_theme;
pub(crate) mod color_scheme;
pub(crate) mod error;
pub(crate) mod float_material;
pub(crate) mod focus_ring;
pub(crate) mod loaded_theme;
pub(crate) mod look;
pub(crate) mod metrics;
pub(crate) mod palette;
pub(crate) mod part_slot;
pub(crate) mod selection;
pub(crate) mod text_style;
pub(crate) mod text_style_overrides;
pub(crate) mod theme_part;
pub(crate) mod theme_set;
pub(crate) mod theme_slots;
pub(crate) mod theme_value_error;

#[cfg(test)]
mod tests;
