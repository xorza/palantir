//! [`SegmentOption`]: one option of a segmented group, a glyph and a label centered on a click
//! target, lit as the pill covers it.

use crate::layouts::grid_cell::GridCell;
use crate::layouts::justify::Justify;
use crate::layouts::stack::Stack;
use std::rc::Rc;

use crate::widgets::glyph;
use crate::widgets::glyph::GlyphPaint;
use crate::widgets::text::Text;
use palantir_core::widget::{Activation, ConfigureDefaults, Lerp, Recorder, Selection, Widget};
use palantir_core::{
    AnimationRequest, AnimationSlot, Axis, Configure, Engagement, Recording, Response,
    SegmentedTheme, Sense, SizeSpec, TextInput, TextWrap, VAlign, WidgetLook,
};

const REST_INK: AnimationSlot = AnimationSlot::new("rest_ink");

/// One option of a segmented group: its cell of the track's grid, an equal share along its axis,
/// and a focusable click target over its glyph and label, centered. It wears
/// [`SegmentedTheme::segment`] over the pill, `selected` while checked, and its label's ink is
/// its resting ink blended toward its checked ink by the share the pill covers,
/// `1 − |pill − index|` clamped to `[0, 1]`.
#[derive(Debug)]
pub(super) struct SegmentOption<'o> {
    pub(super) widget: Widget,
    pub(super) label: TextInput<'o>,
    slot: &'o SegmentedTheme,
    place: SegmentPlace,
}

/// Where a segment sits on its track: the track's axis, the segment's index along it, and where
/// the pill is, in segments from the first, `None` while it draws none.
#[derive(Clone, Copy, Debug)]
pub(super) struct SegmentPlace {
    pub(super) axis: Axis,
    pub(super) idx: u32,
    pub(super) pill_at: Option<f32>,
}

impl<'o> SegmentOption<'o> {
    #[track_caller]
    pub(super) fn new(slot: &'o SegmentedTheme, place: SegmentPlace) -> Self {
        let mut widget = Widget::new().sense(Sense::CLICK).focusable(true);
        widget.configure().default_size(SizeSpec::FILL);
        Self {
            widget,
            label: TextInput::default(),
            slot,
            place,
        }
    }

    pub(super) fn show(
        self,
        ui: &mut Recorder,
        checked: bool,
        glyph: Option<impl GlyphPaint>,
    ) -> Response {
        let Self {
            mut widget,
            label,
            slot,
            place: SegmentPlace { axis, idx, pill_at },
        } = self;
        let response = widget.activation_response(ui, Activation::Toggle);
        let id = response.id;
        // An `Rc` bump, so the slot's ambient text outlives the `&mut Recorder` the record takes.
        let theme = Rc::clone(ui.theme());
        let selection = Selection::from(checked);
        let plan = slot.segment.plan(&response, selection, theme.text);
        let mut look = widget.wear(ui, plan);
        let ink = |look: &WidgetLook| look.text.color.unwrap_or(theme.text.color);
        let rest = ink(slot.segment.unselected.pick(&response, Engagement::Pressed));
        let rest = ui
            .animate(
                AnimationRequest::new(id, REST_INK, rest),
                slot.segment.defaults.transition,
            )
            .value;
        let lit_ink = ink(slot.segment.selected.pick(&response, Engagement::Pressed));
        look.text.color = Lerp::lerp(&rest, &lit_ink, coverage(pill_at, idx, checked));
        let track = u16::try_from(idx).expect("a track holds under 2^16 options");
        let cell = GridCell::along(axis, track);
        let row = Stack::row()
            .gap(slot.gap)
            .child_align(VAlign::Center)
            .justify(Justify::Center);
        ui.with_child_data(cell, |ui| {
            widget.record(ui, Some(&look.chrome), row, |ui| {
                glyph::record(ui, id.with("icon"), &look.text, glyph);
                if !label.is_empty() {
                    Text::new(label)
                        .id(id.with("label"))
                        .style(&look.text)
                        .text_wrap(TextWrap::Truncate)
                        .show(ui);
                }
            });
        });
        response
    }
}

/// The share of segment `idx` the pill covers, the pill at `pill_at` segments from the first:
/// `1 − |pill_at − idx|` clamped to `[0, 1]`. With no pill, the checked segment is whole and the
/// rest bare.
pub(super) fn coverage(pill_at: Option<f32>, idx: u32, checked: bool) -> f32 {
    match pill_at {
        Some(at) => (1.0 - (at - idx as f32).abs()).clamp(0.0, 1.0),
        None => f32::from(checked),
    }
}
