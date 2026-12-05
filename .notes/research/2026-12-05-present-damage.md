# Present damage (2026-12-05)

Facts behind `src/gpu/AGENTS.md`'s *A present names the pixels its frame changed*.

## wgpu 31

- **`Queue::present_with_damage`** takes "a hint of which regions changed since the last present,
  in pixels. Rects are clipped to the surface, and backends without incremental presentation
  ignore them. The texture must still contain the whole frame, since the compositor may use any
  part of it." (`wgpu/src/api/queue.rs`). `present` is it with no rects.
- **wgpu-core** clips each rect to the configured extent and collects the survivors into a `Vec`
  per present (`present.rs`), as hal asks for non-empty rects inside the surface.
- **wgpu-hal** passes them on in Vulkan as `VkPresentRegionsKHR` where the device has
  `VK_KHR_incremental_present` (`vulkan/swapchain/native.rs`), and in EGL to
  `eglSwapBuffersWithDamageKHR` or `EXT`, flipped to EGL's bottom-left origin (`gles/egl.rs`).
  Metal, DX12, WGL, the web and Vulkan through DXGI ignore them.

## Vulkan, `VK_KHR_incremental_present`

- `VkPresentRegionKHR`: each rectangle "has changed since the last image was presented to the
  given swapchain", a portion "that has changed and must be presented"; a count of zero when "the
  entire image has changed and should be presented".
- The origin is the image's upper left, in image pixels, relative to the surface's current
  transform, not the swapchain's `preTransform` (`VK_KHR_incremental_present` issues 2, 3, 5).

## EGL, `EGL_KHR_swap_buffers_with_damage`

- The rects are "the region that has truly changed since the last frame", "only a hint for the
  system compositor"; "applications using this API must still ensure that the entire back buffer
  is consistent". Overlaps are allowed. The origin is the bottom left. Zero rects damage the whole
  surface, as `eglSwapBuffers` does.

## Who reads it

- **Mesa's Vulkan WSI** turns the rects into `wl_surface_damage_buffer` on Wayland
  (`src/vulkan/wsi/wsi_common_wayland.c`) and an XFixes region passed as the Present extension's
  update area on X11 (`wsi_common_x11.c`).
- **GTK 4** passes the frame's painted region, its damage and the stale region of the acquired
  image, as `VkPresentRegionKHR` rects whenever the device has incremental present
  (`gdk/gdkvulkancontext.c`, `end_frame`), and to `eglSwapBuffersWithDamage`, flipped to the
  bottom left, unless the region covers the whole buffer (`gdk/gdkglcontext.c`). Painted is a
  superset of changed, which both specs take.

## Measured: a small change every frame on KWin Wayland

Intel laptop, Vulkan (anv), KWin on Wayland, a 90 Hz panel at scale 2. A 1400 × 780 window
repaints every frame, its one changing line of text a partial frame of about 140 × 37 pixels.
Base is palantir before `PresentDamage`, candidate with it, release builds, ABBA twice, 20 s a run
after 4 s of warm-up. GPU busy is the share of time outside RC6, which counts every client, KWin
included; the app's GPU time is its own render engine time from its DRM fdinfo.

| | base | candidate |
| --- | --- | --- |
| GPU busy | 72.7, 71.6, 70.8, 70.7 % | 54.2, 56.3, 51.1, 57.3 % |
| KWin CPU | 9.3, 10.2, 9.8, 9.9 % | 9.3, 9.4, 9.0, 9.4 % |
| app CPU | 5.6, 5.8, 5.5, 5.6 % | 5.2, 5.3, 5.0, 5.3 % |
| app GPU | 5.0, 5.2, 5.1, 5.0 % | 5.2, 5.3, 5.3, 5.3 % |

- The GPU is busy 71.4 % of the time on average without the hint and 54.7 % with it: KWin
  composites the damaged rect instead of the whole window each frame. The app's own GPU time does
  not move.
- The screen locked during the third set, which presented nothing from then on; those runs are
  dropped.
