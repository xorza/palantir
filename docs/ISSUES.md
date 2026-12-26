# Open issues

- **On OpenGL a lost context or a failed swap is not told as a loss**, in the wgpu fork the crate runs on. Nothing reads
  `glGetGraphicsResetStatus`, and no context is created to report a reset there: EGL asks for robust access without a
  reset notification strategy, WGL for neither, so no device is replaced after a reset (`wgpu-hal/src/gles/`). On EGL a
  failed swap is `SurfaceError::Lost` to `wgpu-core`, and `wgpu` drops that status, so the window keeps its last frame; on
  WGL it is `SurfaceError::Other`, which `wgpu` raises as a validation error, and that panics. Read from the source; no
  driver was made to fail.
