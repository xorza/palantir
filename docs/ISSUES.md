# Open issues

- **On Windows, an app that a Restart Manager shutdown closes ended in a panic of `wgpu-hal`**
  (`gles/wgl.rs`, an unwrapped 0x800707D4) after its windows had closed, seen once, in a session
  with no desktop.
- **The input method's area stands where the focused `TextEdit` was before the frame's layout**
  (`widgets/text_edit/mod.rs`, `Ui::ime_area`), and nothing asks for another frame: a window that
  narrows by 100 px moves a field 100 px and leaves the candidate list at its old place until the next
  frame.
