# Open issues

## Decide

- **Should palantir carry a pick read back from the GPU to the app?** An app that picks in a
  `GpuView` draws object ids and reads one pixel back. wgpu runs the callback of a map only at a
  later submit or poll
  ([`map_async`](https://docs.rs/wgpu/latest/wgpu/struct.Buffer.html#method.map_async)), and an idle
  window makes neither, so the answer waits until something moves.
  - **`GpuFrameCtx::read_back(buffer, land)`** (my pick, once an app picks): palantir maps the
    buffer, runs frames until the bytes land and hands them over ahead of the next `update`, as it
    does for its own screenshots. Bevy has
    [`Readback`](https://docs.rs/bevy/latest/bevy/render/gpu_readback/enum.Readback.html). Cost: a
    public method with no user yet.
  - **The app does it**: a map on submit, then an empty submit and a repaint request in each
    `update` until it lands. egui and iced offer nothing more. Cost: an app that forgets a part
    hangs only in an idle window.
