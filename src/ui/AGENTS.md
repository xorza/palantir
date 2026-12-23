# Preferences

How a person's and a system's reductions reach a frame.

- **Reduced motion, transparency and power are preferences on the `Ui`**, each the system's
  answer unless the app picks one, as the color scheme is; all of them, the frame rate among
  them, are one `UiPreferences`, read and written whole. Reduced motion snaps transitions and
  stops decorative motion, an animation its author marks essential running on; reduced
  transparency draws each material's box as a plain box of its fallback, with no capture, blur or
  effect, as WinUI's acrylic turns into its fallback color
  ([acrylic](https://learn.microsoft.com/windows/apps/design/style/acrylic)).
  Refused: switches in the `Theme`, a person's choice in a theme file that a transition blends.
- **Reduced power follows the OS power-saver mode**, a mode the person sets, so the system
  decides it. Facts and sources: "Power saving" in
  `.notes/research/2026-10-31-system-preferences.md`. Refused: "on battery" alone, which overrides
  a person who chose no saver mode; a palantir battery threshold, a rule the person never set.
- **Reduced power turns transparency off, reduces the frame rate and snaps transitions**, a pick
  by hand winning; paint loops run on at the reduced rate, as a loop shows what the content is.
  Refused: reduced motion under power, which stops a loop a person needs.
- **A reduced frame rate is at most 30 Hz of the panel's nominal rate, on whole refresh
  periods**, input frames included, so each frame lands on a vsync, as WebKit in Low Power Mode
  ([WebKit bug 215745](https://bugs.webkit.org/show_bug.cgi?id=215745)); every host holds every
  cause of a frame to it. Refused: decorative motion alone, which saves nothing on an input frame.
- **The frame rate is a preference of its own, which follows reduced power by default**, so an
  app whose motion must stay smooth picks full and keeps the rest of reduced power, as a native
  app picks its rate (`CADisplayLink.preferredFrameRateRange`, `Surface.setFrameRate`). Refused: a
  cap the app cannot lift, as a browser imposes; full power as the only way to lift it.

# Frames

Why a frame runs, and what may read one.

- **The runtime holds why a frame runs, the host when.** `FrameRuntime` keeps each reason through
  every frame a hidden or held window skips, and one frame takes them all. Refused: a cause on
  `FrameSpec`, which dies with a skipped frame.
- **The host states its own reasons, the runtime weighs them.** An event that is one window's own
  asks for a record, a change every window sees asks each to follow, and a frame leads the others
  unless a follow is its one cause. Refused: letting any frame that recorded lead, with which two
  spinner windows wake each other for ever; a moved baseline as a cause, with which windows that
  share one settings write would each lead the others.
- **`Ui::inspect` inside a record panics**, as the pass has cleared the widgets it reads. Refused:
  an empty list, which reads as "no widgets"; a copy of the last frame's tree, memory and a copy a
  frame for a call nobody makes.
- **A debug mark goes with its flag, by one whole repaint.** The window knows what outline or dim
  its kept pixels carry, and discards its baseline once the flag is off. Refused: the marks in the
  damage baseline, which repaints whole when a flag turns on too, and so hides the partial frame
  the flag is there to show.
