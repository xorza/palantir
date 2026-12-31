//! The bundled widgets: one builder type per widget, each recording a `Widget` and its chrome into
//! the frame.

#![expect(
    clippy::new_without_default,
    reason = "every widget constructor is `#[track_caller]` to mint the widget id, which a derived `Default` cannot capture, and a hand-written one would only rename `new()`"
)]

mod arrow;
mod axis_keys;
pub(crate) mod block;
pub(crate) mod bound_num;
pub(crate) mod button;
pub(crate) mod canvas;
pub(crate) mod checkbox;
mod checkerboard;
pub(crate) mod color_button;
pub(crate) mod color_field;
pub(crate) mod color_picker;
pub(crate) mod color_strip;
pub(crate) mod color_swatch;
pub(crate) mod combo_box;
pub(crate) mod dock;
pub(crate) mod drag_value;
pub(crate) mod edit;
pub(crate) mod editable_label;
pub(crate) mod expander;
pub(crate) mod glyph;
pub(crate) mod gpu_view;
pub(crate) mod grid;
pub(crate) mod material_box;
pub(crate) mod menu;
pub(crate) mod menu_bar;
pub(crate) mod modal;
pub(crate) mod panel;
pub(crate) mod popup;
mod press_edit;
pub(crate) mod progress_bar;
pub(crate) mod radio_group;
pub(crate) mod scroll;
pub(crate) mod separator;
pub(crate) mod slider;
pub(crate) mod spinner;
pub(crate) mod splitter;
pub(crate) mod switch;
pub(crate) mod tabs;
mod texel_grid;
pub(crate) mod text;
pub(crate) mod text_edit;
mod tick;
pub(crate) mod toggle_row;
pub(crate) mod tooltip;
mod valid;
mod value_area;

#[cfg(test)]
mod tests;
