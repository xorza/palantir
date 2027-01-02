# Open issues

## Decide

- **How does an app give a GPU view what it paints?** `GpuView` takes `Rc<RefCell<painter>>`, which
  a record has to write for per-frame values, and a `repaint(bool)` the app keeps by hand.
  `GpuPaint::init` fills the painter's own `Option`, which each `paint` unwraps.
  - *The record passes the parameters by value, and `init` returns the resources (my pick).*
    Palantir compares the parameters, repaints on a move and drops the resources with the device, as
    `TexelSurface` does for a key. Cost: a new public trait and every painter rewritten.
  - *`init` alone returns the resources.* The `Option` goes, the shared painter stays.
  - *As it is.*
- **What does an image say of itself?** `ImageHandle::is_resident` is `false` for an image that
  streams, one lost with its device and one too large for the new device. The showcase and Darkroom
  each keep a state of their own to tell the first two apart.
  - *An enum of the four states (my pick).* Cost: each reader of the `bool` changes.
  - *As it is*, with the state in each app.
- **Do failures reach the app?** A paste that finds nothing and one the system refused are dropped
  alike, a window that fails to open is a log line, and the closure that builds the app cannot
  return an error though what it loads can.
  - *Each comes back (my pick)*: a paste and an open as an action, as `Commands::screenshot` does,
    and a `Result` from the closure, as eframe's `AppCreator`. Cost: three signatures.
  - *As it is.*
- **Is a mode that changes which setters work a type?** `RadioGroup::gap` and `child_align` do
  nothing on segments, `RadioOption::show_with` panics after `icon`, and `zoom_config` panics on a
  scroll of one axis. `AGENTS.md`, "Typestate builder", refuses a mode checked at run time.
  - *Types, as `Panel<L>` has (my pick).* Cost: a type parameter on `Scroll`, and a wider
    `RadioLook::Pip`.
  - *As it is*, with the rule narrowed to say so.
- **Is a value in motion another type than the value?** `Animatable` does its arithmetic in `Self`,
  so a difference of two `Corners` is a `Corners` with negative radii, and a field that snaps needs
  a `Default` nobody reads.
  - *As it is (my pick for now)*: no wrong picture was found to come of it, and the change is the
    largest here.
  - *An associated motion type*, as SwiftUI's `animatableData`.
- **What do the headless hosts lack?** A test forces a frame by `command(|_| {})`, and reads a
  copied image through an app of its own with an action that does nothing.
  - *A call for each, on `Harness` and `OffscreenHost` (my pick).* Cost: two public methods on each.
  - *As it is.*
- **Is `Recorder::expect_center` a second way to ask for a pass?** With `None` it records a still
  frame twice, each frame, where "Another pass is asked by what was read, never outright" refuses a
  `request_relayout`. The same file names it as one of the two ways to ask.
  - *`tracked` alone, with a slack for a place (my pick, if it can say all that Darkroom's wires
    need, which is not tried).*
  - *As it is*, with `None` taken away.
- **Do a button and a text field take a leading icon?** Darkroom fakes one in two places and the
  showcase in one, by a padding and a rectangle worked out by hand. `RadioOption` has `icon`.
  - *The same setter on both (my pick).* Cost: two public setters and a theme gap.
  - *As it is.*
