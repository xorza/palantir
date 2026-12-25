//! One module per navigation entry. A page exposes the `build` the shell's page table calls and
//! emits `scaffold::Section`s into the vstack it is handed.

pub(crate) mod colors;
pub(crate) mod controls;
pub(crate) mod custom_widget;
pub(crate) mod dock;
pub(crate) mod focus;
pub(crate) mod motion;
pub(crate) mod overlays;
pub(crate) mod tabs;
pub(crate) mod text_input;
pub(crate) mod windows;
