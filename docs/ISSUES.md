# Open issues

- **A stack whose content a negative margin makes narrower than its padding takes more than it is offered**
  (`src/layout/axis_slot.rs`, `AxisSlot::inner_avail`). A row with 4.4 px of padding, offered 0.5, over an empty child
  pulled 29.4 px left, a filling text and a fixed box of 19.1: its min-content is 0.5, but its children are offered an
  inner width of 0 rather than of -8.3, the text takes 8 of it, and the row takes 8.5. 2 trees of 60,000 random ones show
  it.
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
- **An animation that paints nothing runs frames without a pause** (`src/host/winit/window/present_schedule.rs`,
  `AcquireOutcome::Skipped`). A frame with no damage presents nothing, so no vsync holds it, and a repaint it asked for
  starts at once. A window whose one `Ui::animate` value reaches no pixel ran 33,700 frames a second and a whole core on a
  handheld APU under Wayland, and 17,900 frames a second on Windows; with the value on screen it ran 57 a second and 7 %
  of a core.
