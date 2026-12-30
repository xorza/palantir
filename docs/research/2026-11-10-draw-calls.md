# Draw calls of a showcase frame (2026-11-10)

How the census of the showcases' tests counts, and what splits a page's draws. Each page is opened
in a `Harness` at the bench surface, settled for three frames, then repainted whole by a resize of 2
px. The counts are the calls that reach wgpu's render pass, after the recorder's dedupe.

- **Text was half to four fifths of a page's draws**, 3 to 24 of 7 to 38, as the text shader has no
  clip of an instance: each run an ancestor clip cut drew alone, many of them cut by one pixel of
  the run's padding. With the glyphs clipped on the CPU, text takes 1 to 5 draws a page, and a batch
  closes only at a rounded clip, a backdrop's barrier or a quad over it.
- **Quads drew one run per change of draw in paint order**, 16 runs for 6 distinct draws on Shapes
  and Gradients. Joined where paint order allows, they reach the fewest their keys give; shadows
  overlap their sources and keep 15 for 11.
- **A group closes where the scissor changed**, so the groups of a page followed its clips.
- **None of it moved a frame past the floor**: `integration/frame/gpu/*` −0.1 to −1.6 % on an Apple
  laptop's GPU (`docs/PERF.md`, "Fewer draws buy no frame time on any host").
