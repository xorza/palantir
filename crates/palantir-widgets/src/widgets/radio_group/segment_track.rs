//! [`SegmentTrack`]: a segmented group's track, its options and the pill that slides under the
//! checked one.

use crate::axis;
use crate::layouts::grid_layout::GridLayout;
use crate::layouts::stack::Stack;
use crate::layouts::track::Track;
use crate::widgets::radio_group::Headed;
use crate::widgets::radio_group::segmented_theme::SegmentedTheme;
use palantir_core::widget::{ConfigureDefaults, Leaf, Lerp, Recorder, Widget};
use palantir_core::{
    AnimationRequest, AnimationSlot, Axis, Chrome, Configure, Layers, MotionRole, Paint, Recording,
    SizeSpec, Sizing, WidgetId,
};

const SLOT: AnimationSlot = AnimationSlot::new("pill");
const FADE: AnimationSlot = AnimationSlot::new("pill_fade");
/// Where the move count wraps, under 2^24 so every count is an exact `f32`; a wrap leaves one
/// fade unseen.
const MOVES_WRAP: u32 = 1 << 20;

/// A segmented group's track: a layer of the pill under a stack of the options, the track's
/// chrome and inset around both. The pill takes an equal share of the track at a fractional
/// place, as [`Sizing::split`] places a progress bar's fill: a spacer of weight `x`, the pill of
/// weight 1 and a spacer of weight `count − 1 − x`, so layout puts it in the pass that sizes the
/// segments and a resize or theme change never leaves it a frame behind. Refused: placing it at
/// last frame's option rects, a frame stale on a resize; a layout mode that places a node
/// between two siblings' rects, for one widget.
#[derive(Clone, Copy, Debug)]
pub(super) struct SegmentTrack<'s> {
    pub(super) id: WidgetId,
    pub(super) slot: &'s SegmentedTheme,
    pub(super) axis: Axis,
}

impl SegmentTrack<'_> {
    /// Records the track over `widget`, the group's node, with the options `options` records;
    /// `options` gets where the pill is.
    ///
    /// The pill heads for the option last frame showed checked, as the options record after it,
    /// to paint over it. A pick by a click or a key has moved that ahead of the record; when the
    /// options differ else, by the app's own value or by a count, the frame records once
    /// more, the idiomatic answer for a parent that draws from what its children report.
    pub(super) fn record<U: Recording>(
        self,
        ui: &mut U,
        mut widget: Widget,
        headed: Headed,
        options: impl FnOnce(&mut U, Option<f32>),
    ) {
        let Self { id, slot, axis } = self;
        let Headed { checked, count } = headed;
        ui.with_state::<TrackMemory, _>(id, |ui, memory| {
            let pill =
                checked.map(|target| self.pill(ui.recorder(), &mut memory.pill, target, count));
            widget.configure().default_padding(slot.track_padding);
            widget.record(ui, Some(&slot.track), Layers::new(), |ui| {
                if let Some(Pill { at, chrome }) = &pill {
                    let rest = (count - 1) as f32;
                    let along = |weight: f32| match axis {
                        Axis::X => SizeSpec::new(Sizing::fill(weight), Sizing::FILL),
                        Axis::Y => SizeSpec::new(Sizing::FILL, Sizing::fill(weight)),
                    };
                    Widget::new()
                        .id(id.with("pill_row"))
                        .size(SizeSpec::FILL)
                        .record(ui, None, Stack::along(axis), |ui| {
                            Widget::new()
                                .id(id.with("pill_before"))
                                .size(along(*at))
                                .record(ui, None, Leaf, |_| {});
                            Widget::new().id(id.with("pill")).size(along(1.0)).record(
                                ui,
                                Some(chrome),
                                Leaf,
                                |_| {},
                            );
                            Widget::new()
                                .id(id.with("pill_after"))
                                .size(along(rest - at))
                                .record(ui, None, Leaf, |_| {});
                        });
                }
                // One Fill track per option, so the options take equal shares even in a track that
                // hugs them, each the widest one's, as CSS Grid's `1fr` tracks size in an auto
                // container. At least one, as a grid that places cells has tracks; a count that
                // moved records the frame again below.
                memory.tracks.clear();
                memory.tracks.resize(count.max(1), Track::FILL);
                let [rows, cols] =
                    axis::rows_cols(axis, memory.tracks.as_slice(), &[Track::FILL][..]);
                let row = Widget::new().id(id.with("options")).size(SizeSpec::FILL);
                row.record(ui, None, GridLayout::new().tracks(rows, cols), |ui| {
                    options(ui, pill.as_ref().map(|pill| pill.at));
                });
            });
        });
    }

    /// The pill heading for segment `target` of `count`: its place and its chrome, faded in after
    /// a move while motion is reduced.
    pub(super) fn pill(
        self,
        ui: &mut Recorder,
        memory: &mut PillMemory,
        target: u32,
        count: usize,
    ) -> Pill {
        let Self { id, slot, .. } = self;
        let last = (count.max(1) - 1) as f32;
        let at = ui
            .animate(AnimationRequest::new(id, SLOT, target as f32), slot.slide)
            .value
            .clamp(0.0, last);
        if memory.at.is_some_and(|at| at != target) {
            memory.moves = (memory.moves + 1) % MOVES_WRAP;
        }
        memory.at = Some(target);
        // Every frame, so the row runs on when motion turns reduced; read only while it is. It
        // heads one move on, so it starts a move behind and its distance to go is the fade.
        let moves = memory.moves as f32;
        let faded = ui
            .animate(
                AnimationRequest::new(id, FADE, moves).with_motion(MotionRole::Essential),
                slot.slide,
            )
            .value;
        let shown = if ui.reductions().motion.is_reduced() {
            (1.0 - (moves - faded)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let chrome = if shown < 1.0 {
            let hidden = Chrome {
                corners: slot.pill.corners,
                paint: Paint::NONE,
            };
            Lerp::lerp(&hidden, &slot.pill, shown)
        } else {
            slot.pill.clone()
        };
        Pill { at, chrome }
    }
}

/// Where the pill draws this frame, in segments from the first, and in what.
#[derive(Debug)]
pub(super) struct Pill {
    pub(super) at: f32,
    pub(super) chrome: Chrome,
}

/// What a segment track keeps from its last frame.
#[derive(Debug, Default)]
struct TrackMemory {
    pill: PillMemory,
    /// Its grid's tracks, one per option, refilled each frame.
    tracks: Vec<Track>,
}

/// The segment the pill last headed for, and how many times it has moved, which its fade while
/// motion is reduced heads for.
#[derive(Debug, Default)]
pub(super) struct PillMemory {
    at: Option<u32>,
    moves: u32,
}
