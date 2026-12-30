# Atlas pools in other renderers (2026-10-28 to 2026-11-12)

How the field shares, grows, binds, shrinks and compacts an atlas, behind
`crates/palantir-render/src/gpu/AGENTS.md`, "Atlases".

## WebRender

Source: `webrender/src/texture_cache.rs`, `texture_pack/mod.rs`, `batch.rs`, `resource_cache.rs`,
servo/webrender `main`.

- **One cache, a list of textures per format and filter**, glyphs and images of one format in lists
  of their own, as they never share a batch. A list grows by a texture, never a bigger one.
- **Large items take a texture of their own**: a side past half the list's size, or past 512
  (`TEXTURE_REGION_DIMENSIONS`).
- **Eviction by age, scaled by pressure**, at a frame's start, so a current item never goes. The age
  limit steps from 400 frames down to 1 as `bytes_allocated / threshold` rises, with
  `MAX_EVICTIONS_PER_FRAME = 32`, lifted past four times the threshold. It stops once the list is
  under its threshold and holds one texture.
- **Compaction moves, bounded per frame.** `run_compaction` takes one list a frame, round robin, and
  moves from the last unit into the first, at most `512*512` pixels; the emptied unit is freed.
- **Two routes for a move**: a blit command a copy, or instanced draws sorted by destination
  (`copy_from_staging_to_cache_using_draw_calls`), for drivers where "submitting hundreds of small
  blit commands" costs too much CPU (`renderer/upload.rs`).
- **A batch binds a set of textures and breaks only on a clash** (`BatchTextures`).
- **Render targets come from a pool apart**, trimmed oldest first over a threshold
  (`gc_render_targets`).

## Skia

Source: `src/gpu/ganesh/GrDrawOpAtlas.cpp`, `src/gpu/ganesh/effects/GrAtlasedShaderHelpers.h`, `main`.

- **Up to four pages of one size, bound together** (`kMaxMultitexturePages`). A new page activates
  only when no page fits the item; with all active, the LRU plot goes.
- **The page rides in the vertex**, 2 bits, and the fragment picks the sampler by a chain of `if`s,
  so a draw never splits by page.
- **Compaction evicts, never copies** (`compact()`): glyphs of a thin last page upload again on
  their next draw, and a page with no recent plot is freed.
- **A scratch texture is rounded up**: `skgpu::GetApproxSize` takes a side to the next power of two
  up to 1024, above it to the midpoint between powers of two.

## Others

- **Impeller**: one atlas that doubles its height and copies the old texture in; it never shrinks,
  and full at the maximum it rebuilds from the current frame's glyphs
  ([flutter/engine#52849](https://www.github.com/flutter/engine/pull/52849)).
- **glyphon 0.11** doubles and rasterizes every cached glyph again; **epaint** uploads a grown atlas
  whole.
- **Zed** (`gpui_wgpu` `wgpu_atlas.rs`): a list of textures per kind, each at least 1024², glyph
  masks and SVG icons in one list; an emptied texture is dropped, nothing is compacted, and a draw
  binds its tile's texture.
- **Chromium** reuses a resource within twice the area asked for and expires an unused one after 5 s
  (`cc/resources/resource_pool.cc`).
- **Rectangle allocators** ([étagère](https://nical.github.io/posts/etagere.html)): guillotine packs
  best and is slowest at thousands of items; "overall the best compromise was the simple shelf
  allocator", which frees each item and merges empty shelves.

## Platforms

- **wgpu**: a texture cannot be resized, nor an array texture gain layers; binding arrays are native
  only; GL has no sRGB view of a linear texture (`DownlevelFlags::VIEW_FORMATS`, wgpu-types 30.0.1).
- **Memory pressure**: macOS `DISPATCH_SOURCE_TYPE_MEMORYPRESSURE`; Windows
  `CreateMemoryResourceNotification`, system-wide; Linux GLib's `GMemoryMonitor`, with levels
  `LOW`, `MEDIUM` and `CRITICAL`.
