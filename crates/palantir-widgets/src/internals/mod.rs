//! What only the tests and benches of other crates reach. **Not a supported API**; it breaks
//! without notice.

pub(crate) mod dock_fixture;
#[cfg(test)]
pub(crate) mod given;
#[cfg(test)]
pub(crate) mod size_trio;

pub use crate::internals::dock_fixture::DockFixture;
pub use crate::widgets::scroll::scroll_state::ScrollState;
pub use crate::widgets::text_edit::edit_state::EditState;
pub use crate::widgets::text_edit::field_state::TextEditState;

pub mod axis {
    pub use crate::axis::internals::{compose_sizing, cross_v};
    pub use crate::axis::{
        compose_point, compose_size, cross, main, main_sizing, main_v, other, spacing,
    };
}
