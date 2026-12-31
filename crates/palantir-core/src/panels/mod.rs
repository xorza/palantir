//! What a panel sizes itself and puts its children by: the [`Layout`](layout::Layout) an app gives
//! a widget, and what one gets to work with. What other toolkits do, with sources and timings, is
//! in `docs/research/2026-12-29-custom-panels.md`.
//!
//! # Decisions
//!
//! - **Core knows no kind of panel.** Palantir's own are layouts like an app's, in the `layouts` of
//!   `palantir-widgets`, which sees the public API alone, so what they can do an app can, and the
//!   compiler holds it. A test holds core to naming none of them. Refused: a crate of their own, a
//!   boundary that holds nothing more; a run of their own in `layout`, with calls no app has.
//! - **A widget has no kind: what it is laid out by is an argument of its one record**, as
//!   `measurePolicy` is of Compose's
//!   [`Layout`](https://developer.android.com/develop/ui/compose/layouts/custom). So nothing can be
//!   made as one kind and recorded as another, and a gap is a field of the layout that reads it,
//!   not a setting of every button. Refused: the layout in the constructor, by which
//!   [`Widget`](crate::widget::Widget) takes a type parameter, or its record waits for a `Ui` it
//!   does not have; a record call or a widget type for each shape of layout, three ways to one
//!   result.
//! - **The alignment of the children is a field of the layout that reads it**, as Compose's
//!   [`Box`](https://developer.android.com/develop/ui/compose/layouts/basics) takes a
//!   `contentAlignment` and its `Row` a `verticalAlignment`, and SwiftUI's
//!   [`HStack`](https://developer.apple.com/documentation/swiftui/hstack) an `alignment`; a child's
//!   own `align` goes before it. Refused: a setting of every widget, as CSS's `align-items`, which
//!   a leaf and a canvas take and ignore.
//! - **A leaf is said, not found out.** [`Leaf`](crate::widget::Leaf) sizes a widget by what it
//!   draws, and a container does not, so one from which every child is gone would else change its
//!   size rule.
//! - **[`Layers`](layers::Layers) is run by core and is no [`Layout`](layout::Layout)**, as the root
//!   of a window, a split frame and an overlay need it with no store to look up.
//! - **Panning is a setting beside the layout** ([`Configure::pans`](crate::Configure::pans)), as a
//!   viewport is a window over any layout: a grid or an app's panel scrolls with no widget between.
//!   Along a panned axis the layout knows of no viewport. It hugs, and places in a box as large as
//!   its content, or as the viewport where that is more, as WPF's
//!   [`ScrollViewer`](https://github.com/dotnet/wpf/blob/main/src/Microsoft.DotNet.Wpf/src/PresentationFramework/System/Windows/Controls/Primitives/ScrollContentPresenter.cs)
//!   arranges what it holds. Refused: a layout that pans, which would have to hold another one; the
//!   viewport's box, in which a wrap stack breaks lines it measured whole.
//! - **A layout reads the size its widget was set to** as [`own`](own_size::OwnSize), since how it
//!   uses its room can depend on it: a canvas that hugs reaches as far as its children do. The body
//!   of a split carries it over from the frame. It is worked out where a layout asks, as most never
//!   do. Refused: plain fields, filled at each run.
//! - **A type core does not know costs an indirect call a run**, and a store and a hash as the
//!   widget records, a few nanoseconds each (`docs/PERF.md`). That is the price of one route for
//!   every layout. Refused: an arm for each of palantir's own, which core would then name.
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
//!   as one that adds to another layout does.
//! - **A method takes one context**, [`MeasureCtx`](measure_ctx::MeasureCtx) or
//!   [`PlaceCtx`](place_ctx::PlaceCtx), by value and with plain fields: a layout names what it uses
//!   of it. Refused: a parameter for each, of which a layout with nothing to keep writes a row of
//!   `()` that only the declaration explains; a `&mut` to the context, as it is a list of
//!   references for one call, and a field taken out of it would be a reference to a reference; a
//!   third context for `content_size`, the measure's less a `kept` that nobody reads.
//! - **A context borrows the children**, at the cost of a second lifetime, so a layout hands them
//!   on as any `&mut`. Refused: the children by value, which a layout would have to reborrow by a
//!   method, as the compiler does it for a plain reference alone.
//! - **The size a widget got stands on the context**, as SwiftUI's
//!   [`placeSubviews`](https://developer.apple.com/documentation/swiftui/layout) takes the bounds
//!   apart from the subviews. Refused: a field of the children, which reads as their size.
//! - **A layout comes with its list as one value**, from
//!   [`with_list`](layout::Layout::with_list), so a layout that reads a list and got none does not
//!   compile. Refused: a parameter of the record for it, a `()` in every other call.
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
//!   as its edge.
//! - **What a layout alone asks of a child, the panel gives it**, a cell of a grid or a point of a
//!   canvas, in a closure around the children
//!   ([`Recording::with_child_data`](crate::Recording::with_child_data)), as `Modifier.weight` of
//!   Compose stands in a
//!   [`RowScope`](https://developer.android.com/reference/kotlin/androidx/compose/foundation/layout/RowScope).
//!   Refused: a setter on every widget, which means something under one parent and by which core
//!   knows the grid; a widget around each cell, a node more for each.
//! - **Child data is read by its type and may be absent**, as SwiftUI's
//!   [`LayoutValueKey`](https://developer.apple.com/documentation/swiftui/layoutvaluekey) has a
//!   default. A child holds one value, the innermost, as it has one parent to read it. Refused: the
//!   type on the layout, by which the children take a type parameter.
//! - **Child data is kept as bytes beside its type**, so reading it is a compare and a copy, with
//!   no store for each type to look up. The type must hold for any bytes or be checked, so a cell
//!   keeps how many tracks it spans past its first, where a zero stands for one.
//! - **The store of child data stands here**, not in `scene::tree`, as the children read it and
//!   this module is below the tree.
//! - **A layout names what it works in, and core keeps it**, one for each type and depth, so a
//!   frame allocates nothing. A run takes it with the list it keeps, as one. Refused: lists of the
//!   layout's own, an allocation at each run.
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
//! - **A layout puts its children by index**, `place(idx, rect)`, into the rows core reads back.
//!   Refused: two slices lent to it, what each measured to and its rect, a list more to fill for
//!   each panel; a call that arranges the child at once, by which each level of nesting holds the
//!   layout on the stack, slower on every panel (`docs/PERF.md`).
//! - **The children reach a layout through a trait object** with two implementors, the measure pass
//!   and the intrinsic one, which stand above this module. Refused: the store of an app's layouts
//!   moved into `layout`, which the record would then import.

pub(crate) mod child_data;
pub(crate) mod kept_data;
pub(crate) mod layers;
pub(crate) mod layout;
pub(crate) mod layout_list;
pub(crate) mod layout_store;
pub(crate) mod layout_with;
pub(crate) mod measure_ctx;
pub(crate) mod measured_children;
pub(crate) mod own_size;
pub(crate) mod place_ctx;
pub(crate) mod placed_children;
pub(crate) mod settings_tables;
pub(crate) mod work_pool;
