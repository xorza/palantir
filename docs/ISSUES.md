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
- The pane size `DockView` hands a tab's body is the one of the frame before (`widgets/dock`), and nothing
  asks for another frame, so what a body draws from it, as the showcase's readouts, stays stale after a
  resize until the next input.
- A `Popup` anchored by a rect the app read from a `Response` stands where that rect was before the frame's
  layout, and nothing asks for another frame, so after a resize it stays off its anchor until the next input,
  as on the showcase's Overlays page.
- `one_state_serves_each_map_of_its_buffer` (`gpu/resource/map_state.rs`) fails now and then: it holds a
  map to be pending right after it was asked for, and another test on the shared device may poll it landed
  by then.
