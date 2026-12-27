# Open issues

- With Shift held, a touchpad's vertical scroll turns sideways on Windows and on X11, where winit
  reports it in lines, as it does a mouse wheel's (`wheel_lines` in `src/host/winit/input/mod.rs`).
  On macOS and Wayland it stays vertical.
