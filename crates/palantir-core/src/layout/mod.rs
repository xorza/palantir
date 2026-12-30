//! Layout: the measure and arrange passes over a recorded forest, and the per-plane rect tables they
//! produce. [`LayoutEngine`](engine::LayoutEngine) owns the scratch, text system and measure cache; the
//! finalized [`FrameLayout`](frame_layout::FrameLayout) is threaded out to cascade, encoder, hit
//! testing and scroll refresh. A container is laid out by one of the [`drivers`], reached by a
//! match over its mode.
//!
//! # Decisions
//!
//! - **A subtree's rects follow from its node.** Every rect and shaped run in a node's subtree is a
//!   function of the subtree's authoring (its `subtree_hash`), the node's own arranged rect, the
//!   class of the offer it was measured at
//!   ([`OfferClass`](crate::primitives::layout::offer::OfferClass)), and what its driver read from
//!   outside the subtree ([`drivers::outside_input`]).
//!   [`CascadeInputHash`](crate::cascade::cascade_input_hash::CascadeInputHash) folds in the rect
//!   and the last, and the class stands beside it, so the incremental cascade and the damage walk
//!   both skip a subtree whose hash, class and cascade input held, and read no rect inside it. The
//!   oracle (`ui::tests::oracle`) checks the retained cascade against a full rebuild after every
//!   frame. Refused: a skip only while every rect of the plane held, which a move anywhere in the
//!   plane turned off; the raw offer in the place of its class, which walks every subtree on each
//!   step of a resize; a hash of each subtree's rects, a second pass over all nodes.
//! - **A container offers each child the width it knows**, a wrap row its own and a grid's Fill
//!   column its share of a finite offer, so text in them wraps or takes its ellipsis, as WPF's
//!   `WrapPanel` measures each child with the panel's constraint
//!   ([source](https://github.com/dotnet/wpf/blob/main/src/Microsoft.DotNet.Wpf/src/PresentationFramework/System/Windows/Controls/WrapPanel.cs)).
//!   Refused: an endless offer where the final width may be smaller, with which text overflows in a
//!   grid that a stack would wrap.
//! - **A scroll's bars are a widget placed by a [`Layout`](crate::panels::layout::Layout)**, once
//!   sizes are known, as an app's own can be. Refused: bars placed at record by
//!   [`Recorder::tracked`](crate::ui::recorder::Recorder::tracked), which records a scroll twice in
//!   the frame it mounts and in each that resizes it; a layout mode for bars alone.
//! - **A child its panel puts nowhere is gone with all in it**, as a collapsed one: no size, no
//!   paint, no input. Compose shows none that a layout did not place either
//!   ([custom layouts](https://developer.android.com/develop/ui/compose/layouts/custom)). It is
//!   known only once laid out, so [`PlaneLayout::nowhere`](plane_layout::PlaneLayout::nowhere)
//!   tells the cascade, which builds its tables again where the list changes, as where a visibility
//!   does.
//!   Refused: rects of no size alone, past which a text still paints, and which Tab still finds.
//! - **A cut label is as wide as its glyphs**, and its offer's class tells one cut from another.
//!   Refused: a label as wide as the offer it was cut to, which moves what follows it by up to a
//!   glyph and a marker.

mod axis_slot;
pub(crate) mod cache;
pub(crate) mod counters;
pub(crate) mod drivers;
pub(crate) mod engine;
pub(crate) mod frame_layout;
pub(crate) mod intrinsic;
pub(crate) mod kept_pool;
mod layout_scratch;
pub(crate) mod measure_cols;
mod node_measure;
mod node_runs;
pub(crate) mod nowhere;
mod pass;
mod plane_input;
pub(crate) mod plane_layout;
pub(crate) mod text;

#[cfg(test)]
mod tests;
