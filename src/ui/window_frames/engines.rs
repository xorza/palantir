//! [`Engines`]: what turns a recorded forest into what is on the screen.

use std::mem;

use crate::cascade::cascade_key::CascadeKey;
use crate::cascade::cascade_source::CascadeSource;
use crate::cascade::engine::CascadeEngine;
use crate::common::tracy;
use crate::damage::Damage;
use crate::damage::dirty_backdrops::DirtyBackdrops;
use crate::damage::engine::{DamageEngine, DamageInput};
use crate::display::Display;
use crate::input::arranged::Arranged;
use crate::layout::engine::LayoutEngine;
use crate::primitives::identity::widget_id::WidgetIdSet;
use crate::scene::forest::Forest;
use crate::text::shaper::TextShaper;
use crate::ui::resources::UiResources;
use crate::ui::window_frames::schedule::FramePlan;

/// Layout, cascade and damage, with the caches each needs to run incrementally.
#[derive(Debug)]
pub(super) struct Engines {
    /// Measure/arrange, plus the measure cache and the `TextSystem` whose clock ages the glyph atlas.
    pub(super) layout: LayoutEngine,
    pub(super) cascade: CascadeEngine,
    /// Retains the previous frame's paint snapshot, making the damage diff incremental.
    pub(super) damage: DamageEngine,
    /// The shared text clock's reading when this window last framed; see [`Self::open_frame`].
    text_frame: Option<u64>,
    /// What the last frame recorded and where it stood, as the cascade reads it.
    recorded: Option<CascadeKey>,
}

/// What a pass recorded, and what it is laid out under.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArrangeInput<'a> {
    pub(super) forest: &'a Forest,
    pub(super) display: Display,
    pub(super) font_epoch: u32,
}

impl Engines {
    pub(super) fn new(text: TextShaper) -> Self {
        Self {
            layout: LayoutEngine::new(text),
            cascade: CascadeEngine::default(),
            damage: DamageEngine::default(),
            text_frame: None,
            recorded: None,
        }
    }

    /// Open the frame of what every window of the host shares: advance the text clock when this
    /// window frames again on the reading it last framed at, and move the images on to it. A window
    /// frames at most once per host frame, so framing again on the same reading proves a host frame
    /// passed; no host can forget the tick (see [`TextShaper::tick_frame`]). Every frame reaches here,
    /// a paint-only one included.
    pub(super) fn open_frame(&mut self, resources: &UiResources) {
        let text = resources.text();
        if self.text_frame == Some(text.frame()) {
            text.tick_frame();
        }
        self.text_frame = Some(text.frame());
        resources.images().open_frame(text.frame());
    }

    /// Measure, arrange and cascade what a pass recorded into `out`. Stale cache entries cannot match
    /// live keys and are reaped in [`Self::sweep`].
    pub(super) fn arrange(&mut self, input: ArrangeInput<'_>, out: &mut Arranged) {
        tracy::zone!("Engines::arrange");
        let ArrangeInput {
            forest,
            display,
            font_epoch,
        } = input;
        self.layout
            .run(forest, display.logical_rect(), &mut out.layout);
        self.cascade.run(
            CascadeSource {
                forest,
                layout: &out.layout,
                display,
                font_epoch,
            },
            &mut out.cascade,
        );
    }

    /// Drop what is kept of the widgets `removed` since the last frame, once a frame.
    pub(super) fn sweep(&mut self, removed: &WidgetIdSet) {
        self.layout.end_frame(removed);
    }

    /// What of the target the frame `plan` ran changed, `removed` the widgets it left out; `None` for
    /// nothing.
    pub(super) fn damage(
        &mut self,
        input: DamageInput<'_>,
        plan: FramePlan,
        removed: &WidgetIdSet,
    ) -> Option<Damage> {
        match plan {
            FramePlan::PaintOnly => self.damage.compute_paint_only(input),
            FramePlan::FullRecord { base, .. } => self.damage.compute(input, removed, base),
        }
    }

    /// Whether the frame recorded what the one before did, where it stood: `key` is its cascade's.
    pub(super) fn note_recorded(&mut self, key: Option<CascadeKey>) -> bool {
        mem::replace(&mut self.recorded, key) == key
    }

    /// The backdrops the last damage left stale.
    pub(super) const fn dirty_backdrops(&self) -> &DirtyBackdrops {
        self.damage.dirty_backdrops()
    }
}
