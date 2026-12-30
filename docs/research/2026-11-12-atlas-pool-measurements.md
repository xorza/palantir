# The atlas pool, measured (2026-11-12 to 2026-11-15)

What the pool's decisions (`crates/palantir-render/src/gpu/AGENTS.md`, "Atlases") rest on. Hosts as
`docs/PERF.md` names them. The moves and the gradient flush are criterion's median of a case that
waits for its device, so each reads a floor of one waited submit: about 250 µs on the apple, 100 on
the handheld, 800 on windows.

## Memory

`cargo atlas-memory`, 240 frames a run, a showcase page at 2560 × 1440 and the modal at 3840 × 2160,
the same bytes on three hosts. *Before* is an atlas for each kind of item.

| scene | before, peak | pool, peak |
|---|---|---|
| a page | 7.3 MiB | 770 KiB |
| a page under `theming` | 7.3 MiB | 1.5 MiB |
| glass | 190.3 MiB | 68.8 MiB |
| blur, frosted | 42.2 MiB | 29.6 MiB |
| the modal at 4K | 43.6 MiB | 31.0 MiB |
| cards | 25.7 MiB | 13.1 MiB |

- **Glass held 128 MiB of results for 10.4 MiB live**: one result wider than the results atlas's
  budget edge grew it to 4096², and its shrink could place that result nowhere. The pool holds 13.0
  MiB, all of it live.
- **The blur's own textures, outside the pool, are now most of every backdrop scene**: 55 MiB of
  glass's 68.8, 28.2 of the modal's 31.0.
- **No scene reaches a list's soft budget**: the mask list peaks at 1 MiB of 8, the half-float list
  at 13 of 32.

## Moves and pages

| case, 16 / 64 / 256 rectangles | apple | board | handheld | windows |
|---|---|---|---|---|
| copy, R8 24² | 260 / 311 / 879 µs | 0.65 / 2.42 / 10.99 ms | 222 / 684 / 2477 µs | 1000 / 1344 / 2552 µs |
| draw, R8 24² | 260 / 260 / 260 µs | 2.22 / 2.23 / 2.28 ms | 107 / 112 / 123 µs | 861 / 885 / 966 µs |
| copy, RGBA16F 128² | 260 / 365 / 1060 µs | 1.04 / 4.50 / 36.75 ms | 286 / 960 / 4015 µs | 1195 / 1620 / 7182 µs |
| draw, RGBA16F 128² | 258 / 255 / 859 µs | 5.24 / 5.75 / 7.79 ms | 153 / 311 / 1054 µs | 1243 / 1433 / 3007 µs |

- **A copy command costs 2.6 µs on the apple, 6.5 on windows, 9.4 on the handheld and 43 on the
  board**, R8 24², `(t₂₅₆ − t₁₆) / 240`.
- **A draw wins or ties at every count on the apple, the handheld and windows.**
- **On the board a draw costs a pass over the whole destination page**, 2.2 ms for a 2048² R8 page
  and 5.1 ms for RGBA16F before its first rectangle, so copies win below about 64 glyphs, and 64
  copies cost about 2.4 ms.
- **Making a 2048² page** costs the board 1.2 to 2.8 ms and the apple up to 0.7 ms, the other two
  nothing past the floor.

## The gradient flush

`atomic/gradient_upload` stages 32 dirty rows a gap apart, as 32 copies (`split`) or one copy over
the gaps (`merged`); `atomic/gradient_atlas/cpu/gap_row` bakes one row again from its ramp, what a
folded clean row costs, as no CPU mirror holds it.

| | apple | board | handheld |
|---|---|---|---|
| split, gap 16 / 32 / 64 / 128 | 252 / 260 / 254 / 253 µs | 1.49 / 1.61 / 1.74 / 2.08 ms | 327 / 330 / 330 / 330 µs |
| merged, gap 16 / 32 / 64 / 128 | 219 / 313 / 543 / 990 µs | 0.51 / 0.93 / 1.75 / 3.54 ms | 230 / 390 / 943 / 1754 µs |
| a row baked, linear / Oklab | 0.69 / 1.58 µs | 5.44 / 11.91 µs | 2.58 / 8.75 µs |

- **A folded row's bake costs more than its staging on every host**, 3 to 27 times. A straight-line
  fit gives a copy 4.6 µs on the apple, about 8 on the handheld and 45 on the board, and a staged
  row 0.22, 0.32 and 0.83 µs: a gap pays to fold up to about 5 linear or 2.6 Oklab rows on the
  apple, 7.2 or 3.5 on the board, 2.9 or 0.9 on the handheld.

## What cost frames, and why it was changed

Bisected on the board, and spiked with switches read at run time in one build.

- **A choice of page in the shader.** A `switch` over four page bindings makes V3D compile every
  arm (`V3D_DEBUG=shaderdb`): the raster fragment 196 → 943 instructions and 4 → 2 threads, the
  backdrop composite, each arm the whole B-spline, 619 → 1340. It cost the board
  `frame/gpu/scrolling` +2.7 to +3.1 % and `modal/scrolling` +6.9 %. Pipelines built for the pages
  they read, and a composite that binds its one result, took both back.
- **Ageing a list under its budget.** `cache_churn` walks 512 scales, and items idle for 400 frames
  went just before their scale came back, though the set fit: `cache_churn/frame` 328 µs on the
  apple, 281 with no ageing below the budget. WebRender evicts under its threshold only with several
  textures in a list (`TextureCache::should_continue_evicting`).
- **A glyph lookup costs about 0.7 ns more than with an atlas for each kind**, in `AtlasPool::stamp`
  and the replay loop: `steady_warm/prepare` +8 to +15 % on four hosts, no frame past its floor.
