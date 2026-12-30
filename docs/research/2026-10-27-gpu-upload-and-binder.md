# The tile index's walks (2026-10-27)

Measured on a mobile AMD iGPU's host, one pinned core, ABBA.

## One tile index

`RectGrid` and `OcclusionPruner` share one `TileIndex` (inline rows plus overflow chains), where each
kept its own.

- **The walks have to inline.** The first shared build ran `rect_grid/realistic` 32 % slower, as the
  walk went through `Iterator::any` closures that did not inline. Plain loops and
  `#[inline(always)]` on `span`, `insert` and `any_over` closed it.
- **Sharing costs about 1 % on the grid paths**, within the drift between two binaries, and the
  pruner's frame gains about 3 %.
