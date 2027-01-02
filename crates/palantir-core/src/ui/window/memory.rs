//! [`Memory`]: what a `Ui` keeps for each widget between frames, swept as one.

use crate::animation::AnimationMap;
use crate::animation::pass_stamp::PassStamp;
use crate::gpu_paint::gpu_views::GpuViews;
use crate::scene::seen_ids::SeenIds;
use crate::ui::window::state::StateMap;

/// What a `Ui` keeps for its widgets between frames, each keyed by widget id: state rows,
/// animation rows and live `GpuView`s. One [`Self::sweep`] drops what departed widgets kept.
#[derive(Debug, Default)]
pub struct Memory {
    pub(crate) state: StateMap,
    pub(crate) animation: AnimationMap,
    /// Live `GpuView`s. The shape records only the redraw epoch; the encoder looks the view up by
    /// the node's `WidgetId`.
    pub gpu_views: GpuViews,
}

impl Memory {
    /// Drop what each widget kept that the frame `ids` just closed removed, each state row a command
    /// made that its record did not claim, and each animation row and view that the record pass
    /// `last` did not touch.
    pub fn sweep(&mut self, ids: &SeenIds, last: PassStamp) {
        let Self {
            state,
            animation,
            gpu_views,
        } = self;
        animation.sweep(last);
        state.sweep(ids);
        gpu_views.sweep(last);
    }
}
