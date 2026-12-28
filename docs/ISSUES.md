# Open issues

- **Windows: a key pressed right behind a click misses the input method.** The input method follows
  the focus at the end of a frame (`NativeWindow::finish`), while a press moves the focus as it
  arrives. With no field focused before, a Korean key sent before the click's frame ran came out as
  `r`, not as a composing `ㄱ`. Seen in `cargo gate-window` before its steps waited for that frame;
  a run in CI also lost such a key whole, its cause unproven.
