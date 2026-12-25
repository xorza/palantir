# Open issues

- A single-line `TextEdit` splices an input method's preedit into the run it shows as it came
  (`widgets/text_edit/composition.rs`, `Composition::splice`), so a preedit that holds a line break is
  drawn on two lines until it commits.
- Signing out of Windows, or shutting it down, asks no window to close (`host/winit`): winit 0.30.13 does
  not handle `WM_QUERYENDSESSION`, so unsaved work goes with no prompt.
- A Linux logout asks no window to close where the desktop sends none a close request (`host/winit`): the
  app registers with no session manager.
- A close request the app vetoes in a minimized window leaves that window minimized (`host/winit`), so the
  prompt it opens there is not seen; Quit in the Dock on macOS then looks as if it did nothing.
