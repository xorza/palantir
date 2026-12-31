//! Shared fixtures for the text suite; each submodule owns one axis: [`key`], [`wrap`],
//! [`truncate`], [`geometry`], [`retention`], [`reuse`].

use cosmic_text::BufferLine;

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdSet};
use crate::primitives::layout::align::{Align, HAlign};
use crate::shape::record_store::RecordStore;
use crate::text::cosmic::CosmicMeasure;
use crate::text::cosmic::cluster_glyph::{self, ClusterGlyph};
use crate::text::cosmic::recycle_pool;
use crate::text::family_keys::{FamilyKey, FamilyKeys};
use crate::text::font_family::FontFamily;
use crate::text::font_scope::FontScope;
use crate::text::font_scope::test_internals::{ARABIC, HEBREW};
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::text::glyph_font::GlyphFont;
use crate::text::key::{LineAlign, TextShapeKey, WrapBound};
use crate::text::mono;
use crate::text::probe::test_internals as probe;
use crate::text::recorded_run::{RecordedRun, TextRunSlot};
use crate::text::request::TextShapeRequest;
use crate::text::request::suite_internals::TestShape;
use crate::text::root::TextRoot;
use crate::text::run::TextRun;
use crate::text::shaped_ref::ShapedTextRef;
use crate::text::shaper::TextShaper;
use crate::text::shaping_font::ShapingFont;
use crate::text::system::TextSystem;
use crate::text::text_cut::{CutEnd, TextCut};
use crate::text::text_pos::TextPos;
use crate::text::wrap::{LineFit, TextWrap, WrapFloor};
use crate::text::{RENDERED_RUN_KEEP_FRAMES, RENDERED_RUN_KEEP_SPREAD_MASK};
use glam::Vec2;

mod fonts;
mod geometry;
mod key;
mod retention;
mod reuse;
mod truncate;
mod wrap;

/// Measurement parameters with the defaults most cases want: bundled Inter Regular, unbounded,
/// `HAlign::Auto`, leading equal to the font size.
fn shape(font_size: f32) -> TestShape {
    TestShape::new(GlyphFont {
        font_size,
        line_height: font_size,
        family: FontFamily::SANS,
        weight: FontWeight::REGULAR,
        slant: FontSlant::Normal,
    })
}

/// The leading a theme's text style defaults to, written out: the text layer knows no theme.
const UI_LEADING: f32 = 1.2;

/// [`shape`] at [`UI_LEADING`], what the cosmic geometry cases pin.
fn ui_shape(font_size: f32) -> TestShape {
    shape(font_size).leading(font_size * UI_LEADING)
}

/// `font` keyed in a table of its own: right for the bundled families, which every table keys
/// first.
fn keyed(font: GlyphFont) -> ShapingFont {
    ShapingFont::new(font, &FamilyKeys::default())
}

/// Height of one line at `shape`'s leading (`Size` ceils fractional leading).
fn one_line_h(shape: TestShape) -> f32 {
    shape.font.line_height.ceil()
}

fn slot(widget_id: WidgetId) -> TextRunSlot {
    slot_at(widget_id, 0)
}

fn slot_at(widget_id: WidgetId, ordinal: u16) -> TextRunSlot {
    TextRunSlot { widget_id, ordinal }
}

fn run(slot: TextRunSlot, request: TextShapeRequest<'_>, wrap: TextWrap) -> RecordedRun<'_> {
    RecordedRun {
        idx: 0,
        slot,
        request,
        wrap,
        halign: HAlign::Auto,
    }
}

/// The mono metric's extent for `text`: unbounded where `shape` commits no width, else its bounded
/// resolve under `fit`. The wrap floor and line count come from [`mono_root`].
fn mono_extent(text: &str, shape: TestShape, fit: LineFit) -> Size {
    let request = shape.unbounded_request(text);
    match shape.bound(fit) {
        None => mono::root(request, WrapFloor::Skip).extent.size,
        Some(bound) => mono::resolve(request, bound).size,
    }
}

fn mono_root(text: &str, shape: TestShape) -> TextRoot {
    mono::root(shape.unbounded_request(text), WrapFloor::Scan)
}

#[derive(Clone, Debug, PartialEq)]
struct GlyphPos {
    x: f32,
    width: f32,
    line_top: f32,
    line_height: f32,
    start: usize,
    end: usize,
}

/// The string the buffer under `key` shaped: a truncating fit's cut, marker included.
fn shaped_text(cosmic: &CosmicMeasure, key: TextShapeKey) -> String {
    let shaped = cosmic.resident_run(key).expect("shaped buffer must exist");
    shaped.buffer.lines.iter().map(BufferLine::text).collect()
}

/// Glyph geometry in the block-local space the renderer and probe see.
fn glyph_poss(cosmic: &CosmicMeasure, key: TextShapeKey) -> Vec<GlyphPos> {
    let shaped = cosmic.resident_run(key).expect("shaped buffer must exist");
    let left = shaped.left;
    shaped
        .buffer
        .layout_runs()
        .flat_map(move |run| {
            run.glyphs.iter().map(move |glyph| GlyphPos {
                x: glyph.x - left,
                width: glyph.w,
                line_top: run.line_top,
                line_height: run.line_height,
                start: glyph.start,
                end: glyph.end,
            })
        })
        .collect()
}
