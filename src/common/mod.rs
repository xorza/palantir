//! Cross-cutting utilities. Submodules are `pub(crate)` at `crate::common::<sub>::<item>`, except
//! [`flag_set`], which holds a macro reached textually.
//!
//! A leaf. The clipboard holds an `Image`, so it is a platform service beside `window` and
//! `display`, and every validation kind, the font length's included, lives in
//! `primitives::math::domain`, so no rule reaches up into `text`.

pub(crate) mod bit_set;
pub(crate) mod block_arena;
pub(crate) mod clock_sweep;
pub(crate) mod content_hash;
pub(crate) mod counters;
pub(crate) mod error_chain;
pub(crate) mod executor;
pub(crate) mod expiry_wheel;
pub(crate) mod expiry_window;
#[macro_use]
pub(crate) mod flag_set;
pub(crate) mod gen_slab;
pub(crate) mod hash;
pub(crate) mod id_counter;
pub(crate) mod keyed_slab;
pub(crate) mod non_max;
pub(crate) mod platform;
pub(crate) mod span;
pub(crate) mod sync;
#[cfg(any(feature = "winit", test))]
pub(crate) mod thread;
pub(crate) mod time;
pub(crate) mod tracy;
pub(crate) mod typed_stores;
