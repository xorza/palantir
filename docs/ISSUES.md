# Open issues

- **On OpenGL a lost context or a failed swap is not told as a loss**, in the wgpu fork the crate runs on. Nothing reads
  `glGetGraphicsResetStatus`, and no context is created to report a reset there: EGL asks for robust access without a
  reset notification strategy, WGL for neither, so no device is replaced after a reset (`wgpu-hal/src/gles/`). On EGL a
  failed swap is `SurfaceError::Lost` to `wgpu-core`, and `wgpu` drops that status, so the window keeps its last frame; on
  WGL it is `SurfaceError::Other`, which `wgpu` raises as a validation error, and that panics. Read from the source; no
  driver was made to fail.
- **A few random trees still break a rule of `a_random_tree_holds_the_rules_of_layout`** past its sweep:
  11 of 1.2 million. In 8 a wrap stack is measured deeper than the lines it is arranged in (seeds 114226, 216458,
  218143, 570814 among them), and in 3 a kept measure and a fresh one differ by the last bit of an `f32` (463047, 581412,
  784113). Not known: whether the layout or the test's bound is wrong.
- **A machine is refused for a need that no drawing code states.** `DeviceRequirements::REQUIRED_DOWNLEVEL`
  (`src/gpu/device/device_requirements.rs`) asks for compute shaders, by its doc for "Palantir's compute pipelines and
  wgpu's indirect-draw validation", but the only compute pipeline in `src` is a test's probe
  (`src/gpu/resource/shader_body/mod.rs`). Read from the source; not run on a device without compute.
