# Open issues

- **On Windows, a `WM_CLOSE` to every top-level window of an app makes it panic as it quits.**
  `wgpu-hal` 31.0.1 keeps a hidden top-level window for its GL instance, which the message destroys;
  the drop of the instance then unwraps the failed `wglMakeCurrent` (`gles/wgl.rs`, 0x800707D4), so
  `WinitHost::run` never returns. An app that draws with Vulkan is hit too, as its instance holds
  every backend. A Restart Manager shutdown sends the message.
