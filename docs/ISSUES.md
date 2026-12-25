# Open issues

- **A grid can take a few px more than its max-content** where two cells span one Fill column between them
  (`src/layout/drivers/grid/grid_axis.rs`, `distribute_span`). Columns `[fill(3) at least 32.4, fill(2), fixed 62.3]`,
  gap 2.6, a text cell over columns 1 and 2 that hugs 67 where its most is 70.9, then a cell of 82.2 over columns 0
  and 1: the grid takes 166.6 and says 162.7 at most, as the narrower first cell leaves the second one more to grow
  column 0 by, and column 0 sets the shared fraction. 2 trees of 100,000 random ones show it.
- **On OpenGL a lost context or a failed swap is not told as a loss**, in the wgpu fork the crate runs on. Nothing reads
  `glGetGraphicsResetStatus`, so no device is replaced after a reset (`wgpu-hal/src/gles/`). On EGL a failed swap is
  `SurfaceError::Lost` to `wgpu-core`, and `wgpu` drops that status, so the window keeps its last frame; on WGL it is
  `SurfaceError::Other`, which `wgpu` raises as a validation error, and that panics. Read from the source; no driver was
  made to fail.
