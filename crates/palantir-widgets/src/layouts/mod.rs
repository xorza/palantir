//! Palantir's own layouts, each a [`Layout`](palantir_core::widget::Layout) as an app's is: the
//! stack, the wrap stack, the canvas and the grid, what they are set to, and the arithmetic they
//! share. What a layout is and may do is decided in `panels` of `palantir-core`.
//!
//! # Decisions
//!
//! - **They are exported beside the widgets**, not in `widget`, as `Panel::hstack` returns a
//!   `Panel<Stack>`, and a widget of an app's own lays out its parts in a row too.
//! - **The parent gives a child its place**, through the scope that its `show` hands the body:
//!   `grid.cell(ui, ..)`, `canvas.at(ui, ..)`. Each takes `&mut self`, so the body of a cell can't
//!   put a child by the grid around it: that does not compile, where it would set data nobody
//!   reads. A panel in between, in the grid's own body, still ignores the cells of its children.
//! - **A canvas is a widget of its own**, as a grid is: its body takes a scope, and a panel's does
//!   not.
//! - **A gap is the length it was set to**, not rounded to `f16` as the lanes of a padding are. A
//!   layout is bytes of its own, with no row of every widget to keep small.
//! - **The arithmetic that shares a line stays private**: it is the rule of `Sizing` over types of
//!   its own, and a panel with another rule writes its own. So do the helpers along an axis, which
//!   as methods of `Axis` would be a public call for each of one line.
//! - **The grid keeps the least and the most of each track**, as they come from the content of its
//!   cells and hold at any size. The tracks are solved again for the size it got.
//! - **The stacks, wrap stacks and canvas keep nothing.** What `place` works out again is at most a
//!   few percent of their layout, and holds for one size alone.

pub(crate) mod axis_share;
pub(crate) mod canvas_layout;
pub(crate) mod content;
pub(crate) mod fill_item;
pub(crate) mod gaps;
pub(crate) mod grid_cell;
pub(crate) mod grid_layout;
pub(crate) mod hug_item;
pub(crate) mod justify;
pub(crate) mod justify_offsets;
pub(crate) mod stack;
pub(crate) mod track;
pub(crate) mod wrap_stack;

#[cfg(test)]
mod tests;
