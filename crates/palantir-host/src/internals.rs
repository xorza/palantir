//! What only the tests and benches of other crates reach. **Not a supported API**; it breaks
//! without notice.

use crate::host::harness::recorded::Recorded;
use palantir_core::App;
use palantir_core::Ui;

pub use crate::host::harness::internals::{Passes, ShowState, TakeAction, Taking};
pub use crate::host::window_frames::WindowFrames;
pub use crate::host::window_frames::presenter::present_facts::{
    PROMOTE_BACKDROP_ROWS_PER_MPX, PROMOTE_HALF_ROWS_PER_MPX, PaintPath, PresentFacts,
    density_share, promote_share, rows_per_mpx,
};
pub use crate::host::window_frames::presenter::present_strategy::PresentStrategy;
pub use crate::host::window_frames::schedule::carried_run::MAX_CARRIED_FRAMES;
pub use crate::host::window_frames::update_rounds::MAX_ROUNDS;

/// `record` as an app of any action, under the settings its host holds, for an
/// [`OffscreenHost`](crate::OffscreenHost) as [`Harness::frame`](crate::Harness::frame) takes one.
/// Its actions go nowhere.
pub fn recorded_app<A: 'static>(record: impl FnMut(&mut Ui<A>)) -> impl App<Action = A> {
    Recorded::new(record, Vec::new())
}
