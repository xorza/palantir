//! One module per navigation entry. A page exposes the `build` the shell's page table calls and
//! emits `scaffold::Section`s into the vstack it is handed.

pub(crate) mod controls;
pub(crate) mod custom_widget;
pub(crate) mod focus;
pub(crate) mod motion;
pub(crate) mod windows;
