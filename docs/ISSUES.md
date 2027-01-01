# Open issues

- **A widget disabled while it is held still reads as held in a handler.**
  `Window::response_for` (`crates/palantir-core/src/ui/window/mod.rs`) gives `disabled: true` with
  `left.is_held()` true, though `Response::disabled` says that `true` empties the presses.
  `Recorder::response_for`, and `ShownFrame::response_for` through it, give no press for the same
  widget in the same frame.
