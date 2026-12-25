# Open issues

- **On Windows, an app that a Restart Manager shutdown closes ended in a panic of `wgpu-hal`**
  (`gles/wgl.rs`, an unwrapped 0x800707D4) after its windows had closed, seen once, in a session
  with no desktop.
