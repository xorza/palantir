//! What a panel sizes itself and puts its children by: the [`Layout`](layout::Layout) an app gives
//! a widget, palantir's own stacks, wrap stacks, layers, canvas and grid on the same trait, and the
//! arithmetic they share. What other toolkits do, with sources and timings, is in
//! `docs/research/2026-12-29-custom-panels.md`.
//!
//! # Decisions
//!
//! - **Palantir's own panels are layouts like an app's**, so what they can do an app can. They
//!   stand below `scene` and `layout`, where they can name no tree, pass or scratch. Refused:
//!   drivers for them in `layout`, with calls no app has; `palantir-widgets` as their home, as
//!   `Widget::hstack` and core's own overlay need them below.
//! - **The scroll is a driver** of `layout`: it is a window over a layout, with a pan and an extent
//!   for the next frame, and runs the stack or the layers inside it as layouts.
//! - **A layout is a plain value, with a `measure` and a `place`.** One type holds both halves, so
//!   neither can stand beside another's, and its bytes hash and compare with no trait of ours, as
//!   an effect's parameters do. Refused: a fn beside its props for each half; `Hash`, which `f32`
//!   lacks.
//! - **A layout reads one list of any length beside its settings**, as the tracks of a table. It is
//!   copied as the widget records, into one buffer for each type of layout, and its bytes count as
//!   the settings' do, so one changed entry measures again. Refused: the tracks in a fixed array of
//!   the layout, which bounds them; one list for this and for what `measure` leaves, a track with
//!   its range in it, as a layout that keeps lines has no entry to write to.
//! - **A layout names its list, what it keeps and what it works in as types**, a `()` for each it
//!   has no use of, so a wrong one does not compile. Rust has no defaults for associated types
//!   ([tracking issue](https://github.com/rust-lang/rust/issues/29661)), so each layout writes all
//!   three. Refused: `children.list::<T>()`, by which a wrong type panics as the panel first runs;
//!   children generic over the layout, as a panel could not hand its children to another's method,
//!   as the stack does to the layers.
//! - **A method takes one context**, [`MeasureCtx`](measure_ctx::MeasureCtx) or
//!   [`PlaceCtx`](place_ctx::PlaceCtx), by value and with plain fields: a layout names what it uses
//!   of it. Refused: a parameter for each, of which a layout with nothing to keep writes a row of
//!   `()` that only the declaration explains; a `&mut` to the context, as it is a list of
//!   references for one call, and a field taken out of it would be a reference to a reference; a
//!   third context for `content_size`, the measure's less a `kept` that nobody reads.
//! - **A context borrows the children**, at the cost of a second lifetime, so a layout hands them
//!   on as any `&mut`. Refused: the children by value, which a layout would have to reborrow by a
//!   method, as the compiler does it for a plain reference alone.
//! - **`place_by` takes a layout with no list alone**, so one forgotten does not compile. Refused:
//!   an empty list there, by which a table shows nothing.
//! - **Measure, then place**, as the size a widget gets is not always the one it asked for: a
//!   `Fill` grows. Refused: one fn that does both, as Compose and iced have, whose rects would be
//!   those of the size asked for.
//! - **The layout measures each child itself, once, at a room it picks.** A dock's second child
//!   gets what its first left. A second measure panics, as in Compose; what a layout must know
//!   sooner it asks of `min_content` and `max_content`. Refused: all children measured ahead, which
//!   leaves out every panel of columns; any number of measures, by which the cost of nested panels
//!   multiplies.
//! - **A layout says how it used its room, and core works out where the answer holds**, by
//!   [`Room`](crate::primitives::layout::room::Room) and
//!   [`fits`](measured_children::MeasuredChildren::fits), so a panel that nothing squeezes keeps
//!   its measure through a resize. Refused: a plain offer alone, as WPF's, with which each step of
//!   a resize measures again; a bound the app declares, a wrong one of which shows a stale layout.
//! - **A panel answers a size and a floor**, as a child does, so it passes on what a scroll in it
//!   can give up. Refused: a size alone, with which a column over a scrolling list overflows its
//!   box.
//! - **The minimum and natural sizes are `measure` run again**, over children that answer theirs,
//!   so an app writes nothing for them. `content_size` answers them for less where they are a sum
//!   or a maximum, as a `MeasurePolicy` of Compose overrides its intrinsic sizes; a test holds each
//!   of palantir's to its own measure. Refused: an unbounded offer for the minimum too, as Compose
//!   has, by which a panel that wraps reports one long line as its least.
//! - **Every method works in `Work`**, `content_size` too, as every method of SwiftUI's
//!   [`Layout`](https://developer.apple.com/documentation/swiftui/layout) gets its cache: a panel
//!   that sums tracks needs a list for them.
//! - **A collapsed child is not among the children**, as `display: none` makes no box in CSS. It
//!   stands at the inner corner with no size. Refused: a rect for it, with which each layout must
//!   know to spend no gap on it.
//! - **A child's settings are the ones a widget has**
//!   ([`LayoutChild`](crate::primitives::layout::layout_child::LayoutChild)): a dock reads `align`
//!   as its edge. Refused: settings of the layout's own on each widget, a side table and a type
//!   parameter on every record.
//! - **A layout names what it works in, and core keeps it**, one for each type and depth, so a
//!   frame allocates nothing. Refused: lists of the layout's own, an allocation at each run.
//! - **What `measure` leaves for `place` is a `Vec` of plain data, or `()`, not `Work`.** A frame
//!   that keeps the measure and not the size runs `place` alone, so the cache copies the data with
//!   the rest of the measure, in one buffer. Its entries are made of 32-bit words, so the buffer
//!   holds every type and no code is unsafe. A layout names the whole `Vec`, as it does its `Work`,
//!   so one that keeps nothing takes a `()`. Refused: naming the entry alone, by which a layout
//!   with nothing to keep takes a list of `()`; a `Work` for each widget, as SwiftUI has a `Cache`
//!   for each, which is a lookup and an allocation a widget, as rows scroll in too; content sizes
//!   asked for in `place`, from which it solves again, as Masonry does, which is dear where
//!   `measure` is.
//! - **A run for a content size keeps nothing**, as it answers for a room the widget does not have.
//! - **Palantir's panels are run by the `LayoutMode` of their widget**, not by a `place_by`, so a
//!   gap set after `Widget::grid_tracks` counts.
//! - **The arithmetic that shares a line stays private**: it is the rule of `Sizing` over types of
//!   its own, and a panel with another rule writes its own.
//! - **The grid keeps the least and the most of each track**, as they come from the content of its
//!   cells and hold at any size. The tracks are solved again for the size it got.
//! - **The stacks, wrap stacks, layers and canvas keep nothing.** What `place` works out again is
//!   at most a few percent of their layout, and holds for one size alone.
//! - **A layout puts its children by index**, `place(idx, rect)`, into the rows core reads back.
//!   Refused: two slices lent to it, what each measured to and its rect, a list more to fill for
//!   each panel; a call that arranges the child at once, by which each level of nesting holds the
//!   layout on the stack, slower on every panel (`docs/PERF.md`).
//! - **The children reach a layout through a trait object** with two implementors, the measure pass
//!   and the intrinsic one, which stand above this module. Refused: the store of an app's layouts
//!   moved into `layout`, which the record would then import.

pub(crate) mod axis_share;
pub(crate) mod canvas;
pub(crate) mod child_settings;
pub(crate) mod fill_item;
pub(crate) mod grid;
pub(crate) mod hug_item;
pub(crate) mod justify_offsets;
pub(crate) mod kept_data;
pub(crate) mod layers;
pub(crate) mod layout;
pub(crate) mod layout_list;
pub(crate) mod measure_ctx;
pub(crate) mod measured_children;
pub(crate) mod place_ctx;
pub(crate) mod placed_children;
pub(crate) mod run_layout;
pub(crate) mod stack;
pub(crate) mod work_pool;
pub(crate) mod wrap_stack;
