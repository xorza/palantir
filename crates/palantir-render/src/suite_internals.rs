//! What only the tests of other crates reach and only a test build holds. **Not a supported API**;
//! it breaks without notice.

pub use crate::gpu::test_gpu::suite_internals::isolated_headless_test_gpu_capped;
pub use crate::renderer::frontend::composer::paint_order::suite_internals::{Closes, GroupCloses};
