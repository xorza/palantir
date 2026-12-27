//! [`Memory`]: what a `Ui` keeps for each widget between frames, swept as one.

use crate::animation::AnimationMap;
use crate::animation::pass_stamp::PassStamp;
use crate::gpu::gpu_paint::gpu_views::GpuViews;
use crate::primitives::identity::widget_id::WidgetIdSet;
use crate::ui::window::state::StateMap;

/// What a `Ui` keeps for its widgets between frames, each keyed by widget id: state rows,
/// animation rows and live `GpuView`s. One [`Self::sweep`] drops what departed widgets kept.
#[derive(Debug, Default)]
pub(crate) struct Memory {
    pub(crate) state: StateMap,
    pub(crate) animation: AnimationMap,
    /// Live `GpuView`s. The shape records only the redraw epoch; the encoder looks the view up by
    /// the node's `WidgetId`.
    pub(crate) gpu_views: GpuViews,
}

impl Memory {
    /// Drop what each widget in `removed` kept, each animation row the record pass
    /// `last` did not tick, and each view its frame did not record.
    pub(crate) fn sweep(&mut self, removed: &WidgetIdSet, last: PassStamp) {
        let Self {
            state,
            animation,
            gpu_views,
        } = self;
        animation.sweep(last);
        state.sweep_removed(removed);
        gpu_views.sweep(removed, last.render_frame_idx());
    }
}
