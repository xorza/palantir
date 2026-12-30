# How toolkits let an app size a panel from its children (2026-12-29)

Read from the sources at the commits named, for the decisions in the module doc of `panels`, in
`palantir-core`.

| Toolkit | An app writes | It measures a child | Its minimum and natural size |
| --- | --- | --- | --- |
| WPF | `MeasureOverride`, `ArrangeOverride` | in the first, at an offer it picks | none: one desired size |
| SwiftUI | `sizeThatFits`, `placeSubviews` | in either, as often as it likes | the first, offered zero or nothing |
| Compose | one `measure`, which returns the size and the placing | once, a second time throws | `measure` again over the children's own, or an override |
| Masonry | `measure`, `layout` | in either, cached | `measure`, asked for `MinContent` or `MaxContent` |
| iced | one `layout` | in it, within limits | none, a `Length` hint |
| Flutter | `getSize`, `performLayout` of a delegate | in the second alone | the size without the children |

- **WPF**: `MeasureOverride(availableSize)` answers "the element's own desired size", and its sample
  warns that an answer of `PositiveInfinity` throws in the caller, while an offer of it is ordinary
  ([reference](https://learn.microsoft.com/en-us/dotnet/api/system.windows.frameworkelement.measureoverride)).
- **SwiftUI**: `Layout` is a protocol of two methods. A parent may offer zero, for the minimum,
  infinity, for the maximum, or leave the size unspecified, for the ideal
  ([`sizeThatFits`](https://developer.apple.com/documentation/swiftui/layout/sizethatfits(proposal:subviews:cache:))).
  A `Cache` of the layout's own reaches both, for values and for "working storage, like temporary
  Swift arrays"
  ([`makeCache`](https://developer.apple.com/documentation/swiftui/layout/makecache(subviews:))).
- **Compose**, at `2beabf36b`: "A `Measurable` can only be measured once inside a layout pass"
  ([`Measurable.kt`](https://github.com/androidx/androidx/blob/androidx-main/compose/ui/ui/src/commonMain/kotlin/androidx/compose/ui/layout/Measurable.kt)).
  An intrinsic size nobody overrides is `measure` run over children that answer their own intrinsic
  size, offered no bound on the axis asked about, for the minimum too
  ([`MeasurePolicy.kt`](https://github.com/androidx/androidx/blob/androidx-main/compose/ui/ui/src/commonMain/kotlin/androidx/compose/ui/layout/MeasurePolicy.kt)).
  The docs call it an approximation that is not right for every layout
  ([guide](https://developer.android.com/develop/ui/compose/layouts/intrinsic-measurements)).
- **Masonry**, at `57a920fe8`: `measure(axis, len_req, cross_length)` answers one length, `len_req`
  one of `MinContent`, `MaxContent` and `FitContent(space)`, and may run any number of times
  ([`widget.rs`](https://github.com/linebender/xilem/blob/main/masonry_core/src/core/widget.rs)).
- **iced**, at `1778a675d`: `Widget::layout(tree, renderer, limits)` sizes and places in one go
  ([`widget.rs`](https://github.com/iced-rs/iced/blob/master/core/src/widget.rs)).
- **Flutter**, at `ad4bea061`: the size of a `MultiChildLayoutDelegate` "cannot depend on layout
  properties of the children", so that a delegate has no intrinsic sizes to answer; who needs it
  writes a render object
  ([`custom_layout.dart`](https://github.com/flutter/flutter/blob/master/packages/flutter/lib/src/rendering/custom_layout.dart)).
  `Widget::placed` stands there today.

## Whose own panels stand on it

- **SwiftUI**: `HStackLayout` "behaves like an `HStack`, but conforms to the `Layout` protocol", as
  its vertical, layered and grid peers do
  ([`HStackLayout`](https://developer.apple.com/documentation/swiftui/hstacklayout)). A layout reads
  a subview's own values through its proxy
  ([`LayoutValueKey`](https://developer.apple.com/documentation/swiftui/layoutvaluekey)).
- **Compose**: `Row` is a `RowMeasurePolicy`, an `internal` type on the public `MeasurePolicy`, which
  reads each child's weight and alignment from its `parentData`
  ([`Row.kt`](https://github.com/androidx/androidx/blob/androidx-main/compose/foundation/foundation-layout/src/commonMain/kotlin/androidx/compose/foundation/layout/Row.kt)).
- **Flutter**: `RenderFlex` extends the public `RenderBox`, a child's settings in `FlexParentData`
  ([`flex.dart`](https://github.com/flutter/flutter/blob/master/packages/flutter/lib/src/rendering/flex.dart)).

## What the offers a measure holds from are worth

Counted at `e889cd749` on a recent Apple laptop, one ABBA run, 3 s a case. In copy B the stacks, the
wrap stacks and the layers said their measure holds at its own offer alone, as a panel that reads its
room must; the canvas and the grid were left as they are.

| Case | A | B |
| --- | --- | --- |
| `integration/frame/cpu/resizing` | 52.5, 52.4 µs | 58.3, 58.1 µs (+11 %) |
| `integration/frame/cpu/partial` | 33.1, 33.1 µs | 33.0, 33.0 µs |
| `integration/frame/cpu/scrolling` | 40.4, 40.5 µs | 40.4, 40.4 µs |
| `atomic/text_edit/cpu/resized_multiline_height` | 1.65, 1.64 µs | 1.66, 1.65 µs |

`measure_cache/{broad,deep}/resizing` do not run in B: they assert that the whole scene is restored.
In A they take 82.0 and 19.0 µs, and with the cache emptied (`forced_miss`) 119 and 30.7 µs, the most
that B could cost them.

## What a content size of its own is worth

Timed on 2026-12-30 on a recent Apple laptop, 1 s a case, the layout cache emptied, with the canvas,
the layers and the stacks on `Layout`. In copy B no layout answers `content_size`, so each size
asked for is a run of `measure`. The other half of the run was disturbed and is left out.

| Case | With it | B |
| --- | --- | --- |
| `atomic/layout/cpu/forced_miss` | 41.0 µs | 51.0 µs (+24 %) |
| `atomic/layout/cpu/canvas_forced_miss` | 71.0 µs | 100.4 µs (+41 %) |
| `measure_cache/broad/forced_miss` | 150.9 µs | 195.4 µs (+29 %) |
| `measure_cache/deep/forced_miss` | 46.3 µs | 51.8 µs (+12 %) |
