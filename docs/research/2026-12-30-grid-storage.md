# Where a grid keeps its tracks and what it solved of them (2026-12-30)

Read from the sources at the commits named, for a grid of palantir's on the public `Layout`. How the
toolkits shape a layout at large is in [2026-12-29-custom-panels.md](2026-12-29-custom-panels.md).

| Toolkit | The tracks | From measure to place |
| --- | --- | --- |
| Compose | a list the layout holds | the placing closure captures the solved tracks |
| WPF | a list on the element | fields of each track definition |
| SwiftUI | values the layout holds | the `Cache` of the layout |
| Flutter's table | a map on the render object | nothing: one method sizes and places |
| Masonry | two `Vec`s on the widget | nothing: `layout` solves again |

- **Compose**, at `7f825b6d1`: `GridMeasurePolicy.measure` solves the tracks, measures the children,
  and returns `layout(width, height) { … }`, a closure that reads `trackSizes`
  ([`Grid.kt`](https://github.com/androidx/androidx/blob/androidx-main/compose/foundation/foundation-layout/src/commonMain/kotlin/androidx/compose/foundation/layout/Grid.kt)).
  The grid is `internal`, on the public `MeasurePolicy`.
- **WPF**, at `aaa63f8ee`: `MeasureOverride` leaves what it found on `DefinitionsU` and
  `DefinitionsV`, and `ArrangeOverride` sizes them for the size the grid got, by `SetFinalSize`
  ([`Grid.cs`](https://github.com/dotnet/wpf/blob/main/src/Microsoft.DotNet.Wpf/src/PresentationFramework/System/Windows/Controls/Grid.cs)).
- **SwiftUI**: the `Cache` reaches both `sizeThatFits` and `placeSubviews`
  ([`makeCache`](https://developer.apple.com/documentation/swiftui/layout/makecache(subviews:))).
- **Flutter**, at `15d014289`: `RenderTable` keeps `_rowTops` and `_columnLefts` for painting and
  hit tests, not for a later placing
  ([`table.dart`](https://github.com/flutter/flutter/blob/master/packages/flutter/lib/src/rendering/table.dart)).
- **Masonry**, at `57a920fe8`: `Grid::layout` calls `resolve_track_lengths` for both axes, as
  `measure` does, over child lengths the context caches
  ([`grid.rs`](https://github.com/linebender/xilem/blob/main/masonry/src/widgets/grid.rs)).

## What `place` costs palantir's panels

Sampled at `67b5bf877` with the review fixes on it, on a recent Apple laptop, 3 s a case, the layout
cache emptied. A share is of the time on top of the stack, and a function inlined into another
counts as that one. They bound what a kept list could save; no gain was timed.

| Case, `atomic/layout/cpu` | Function | Share |
| --- | --- | --- |
| `wrap_forced_miss` | `WrapStack::place`, which breaks the lines again | 5.3 % |
| `forced_miss`, the mixed scene | `Placing::place` of a `Stack`, `Stack::place` in it | 2.9 % |
| `waterfall_forced_miss` | `Waterfall::place`, which finds the columns again | 13.8 % |
| `grid_forced_miss` | `Grid::cell`, a child's cell held inside the tracks | 10.8 % |
| `grid_forced_miss` | the grid's `arrange` | 7.3 % |

## A child put nowhere

At `1512955f5`, a panel of 100 × 100 whose `Layout` puts no child, over a row that holds a cell of
30 × 20: the row has no size, and the cell is 30 × 20 at the panel's corner. The same row in a grid
with no tracks has a cell of no size.

## The grid as a layout

Against `1512955f5`, on the same laptop, the least of two legs a case, the layout cache emptied in
each `forced_miss`:

| Case | Change |
| --- | --- |
| `atomic/layout/cpu/grid_forced_miss` | +2.0 %, its two legs 3 % apart |
| `measure_cache/cpu/grid/forced_miss` | +6.6 % |
| `measure_cache/cpu/grid/cached`, `resizing` | −2.2 %, −1.6 % |
| the other panels' `forced_miss` | −3.2 to −10.7 % |
| `integration/frame/cpu`, 8 cases | −0.3 to −2.0 % |

The grid on `Layout` with the runner as it was took 18 to 23 % longer in the first case. Calls that
inline, no second walk for the rects placed or for the children left unmeasured, and a memo hit
apart from its miss took that to 11 %; a cell inside its tracks held by one check, and no list of
cells for a content size, to 5 %. One call for both content sizes of a child, tried and not kept,
took another 3 % off the grid and nothing off a row.

With the children of a panel in a list its layout reads itself, not through the pass, the same day:

| Case | Before | With the list |
| --- | --- | --- |
| `atomic/layout/cpu/grid_forced_miss` | +1.9 to +2.6 % | −3.1 to −4.0 % |
| `measure_cache/cpu/grid/forced_miss` | +6.5 % | +3.9 to +5.2 % |
| `atomic/layout/cpu/canvas_forced_miss` | −10.2 % | −17.6 % |
| the other panels' `forced_miss` | −2.2 to −7.7 % | −3.0 to −9.7 % |
| `integration/frame/cpu`, 4 cases | −0.3 to −1.3 % | 0.0 to −1.4 % |

The list alone took trees of small stacks up to 10 % longer, as the compiler then left the
`content_size` of a stack out of line; `#[inline]` there took that back, and on the call it makes
for each child took 1 to 3 % off small layers and wrap stacks. In trees of 121 panels of three
children each, a grid takes 3.8 % less with the list, an app's own panel 2.0 %, a canvas and layers
2.4 %, a wrap stack 2.3 % and a row 0.6 %. The bounds of each child found as a layout asks for them,
not as the list is filled, lost what the grids and the canvas had gained. `#[inline]` on the grid's
`content_size` took 1 % off one grid and put 2 % on the other. What the grid of texts still takes
longer is spread over the calls for each child and each track.

Over 8,017 random trees at three sizes, 363,948 nodes, every node with a size stands within
0.00005 px of where the driver put it.
