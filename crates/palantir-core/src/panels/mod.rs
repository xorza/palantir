//! What a panel sizes itself and puts its children by: the [`Layout`](layout::Layout) an app gives
//! a widget, palantir's own stacks, wrap stacks, layers and canvas on the same trait, and the
//! arithmetic they share with the grid. What other toolkits do, with sources and timings, is in
//! `docs/research/2026-12-29-custom-panels.md`.
//!
//! # Decisions
//!
//! - **Palantir's own panels are layouts like an app's**, so what they can do an app can. They
//!   stand below `scene` and `layout`, where they can name no tree, pass or scratch. Refused:
//!   drivers for them in `layout`, with calls no app has; `palantir-widgets` as their home, as
//!   `Widget::hstack` and core's own overlay need them below.
//! - **The grid and the scroll stay drivers** of `layout`. A grid's tracks are a list of any
//!   length, which no fixed-size layout holds, and what the measure solved of them is kept for the
//!   arrange. A scroll is a window over a layout, with a pan and an extent for the next frame; it
//!   runs the stack or the layers inside it as layouts.
//! - **A layout is a type of plain bytes, with a `measure` and a `place`.** One type holds both
//!   halves, so neither can stand beside another's, and its bytes hash and compare with no trait of
//!   ours, as an effect's parameters do. Refused: a fn beside its props for each half; `Hash`,
//!   which `f32` lacks.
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
//! - **A collapsed child is not among the children**, as `display: none` makes no box in CSS. It
//!   stands at the inner corner with no size. Refused: a rect for it, with which each layout must
//!   know to spend no gap on it.
//! - **A child's settings are the ones a widget has**
//!   ([`LayoutChild`](crate::primitives::layout::layout_child::LayoutChild)): a dock reads `align`
//!   as its edge. Refused: settings of the layout's own on each widget, a side table and a type
//!   parameter on every record.
//! - **A layout names what it works in, and core keeps it**, one for each type and depth, so a
//!   frame allocates nothing. It carries nothing from `measure` to `place`, as a kept measure runs
//!   no `measure`. Refused: lists of the layout's own, an allocation at each run.
//! - **A layout puts its children by index**, `place(idx, rect)`, into the rows core reads back.
//!   Refused: two slices lent to it, what each measured to and its rect, a list more to fill for
//!   each panel; a call that arranges the child at once, by which each level of nesting holds the
//!   layout on the stack, slower on every panel (`docs/PERF.md`).
//! - **The children reach a layout through a trait object** with two implementors, the measure pass
//!   and the intrinsic one, which stand above this module. Refused: the store of an app's layouts
//!   moved into `layout`, which the record would then import.

pub(crate) mod axis_share;
pub(crate) mod canvas;
pub(crate) mod fill_item;
pub(crate) mod hug_item;
pub(crate) mod justify_offsets;
pub(crate) mod layers;
pub(crate) mod layout;
pub(crate) mod measured_children;
pub(crate) mod placed_children;
pub(crate) mod run_layout;
pub(crate) mod stack;
pub(crate) mod work_pool;
pub(crate) mod wrap_stack;
