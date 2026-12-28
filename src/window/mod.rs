//! Backend-agnostic window vocabulary shared by the recorder ([`Ui`](crate::Ui)) and the
//! windowing host ([`WinitHost`](crate::WinitHost)), so [`WindowOutbox`](window_outbox::WindowOutbox),
//! [`RecordLevels`](record_levels::RecordLevels) and
//! [`WindowConfig`](window_config::WindowConfig) carry no winit/wgpu types.

pub(crate) mod cursor_icon;
pub(crate) mod error;
pub(crate) mod ime_area;
pub(crate) mod record_levels;
pub(crate) mod screenshot;
pub(crate) mod vsync;
pub(crate) mod waker;
pub(crate) mod window_commands;
pub(crate) mod window_config;
pub(crate) mod window_directory;
pub(crate) mod window_geometry;
pub(crate) mod window_outbox;
pub(crate) mod window_place;
pub(crate) mod window_placement;
pub(crate) mod window_token;
