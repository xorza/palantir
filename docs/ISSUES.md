# Open issues

- **A popup or menu opened while its trigger is not recorded opens later by itself.**
  `Menu::open(commands, id)` makes a state row for an id no frame holds. Nothing drops it, as
  `Memory` sweeps state only for ids the last frame recorded: `Menu::is_open` says yes with no
  trigger on screen, and the menu shows once the trigger is back, 50 frames later in a test. Every
  `UiCommands::change_state` of an absent id leaves such a row for the life of the `Ui`.
- **`Expander::show` gives an id that `Expander::{open, close, is_open}` do not take.** The response
  carries the header's, `id.with("header")`, and the three add `"header"` again. An open expander
  reads closed by `response.id`.
- **A hidden `Modal` still blocks the window.** `visibility` goes to the panel, and the root that
  holds the scrim keeps its own. Under `Hidden` and `Collapsed` alike the modal shows no panel, and
  its root takes the pointer from what is below.
- **Two popups on one trigger share one open state.** `TriggerRow` keys it by the trigger and a
  closed `TriggerOwner`, so two `PopupTrigger`s of their own ids on one button open and close in
  the same click, and none shows. `Menu::context` on a `TextEdit` shares the field's own menu: a
  right click shows both at one point, the app's over the field's.
- **`Scroll::zoom_config` depends on the order of the setters.** It adds `Sense::PINCH` at once, so
  a `sense(..)` after it drops the pinch: content of 50 px stays 50 px where the other order
  zooms it.
- **A font can be loaded in a record.** `TextShaper::load_font` takes `&self`, and a shaper is
  `Clone` and public, where `Assets` takes `&mut self` and is no `Clone` to rule this out
  (`crates/palantir-core/src/ui/AGENTS.md`, "What all windows share is `Assets`"). One loaded in
  each record asks for a repaint in every frame.
- **An `IconHandle` of one host draws another icon in a second host.** Each registry counts its
  sets from 0, so the first set of each has the same id. `IconRegistry::get` says it panics on a
  handle that crossed between hosts.
- **`RgbaF32::mix` blends as if premultiplied, on a type whose alpha is straight.** White mixed
  half with `TRANSPARENT` is a half-clear grey.
- **`PaintAnimation::{alpha, turn, with_alpha, with_turn}` take NaN and infinity in silence**, and a
  shape with such an alpha is not seen. `AGENTS.md`, "Input validation", has a value of per-frame
  authoring panic at its caller, and each numeric parameter's doc name its kind.
- **`EffectSource::reach` does nothing on a color effect**, where it compiles.
- **`Image::from_png` gives an `io::Error`** for a file that is no PNG, for one over the size limit
  and for one with no texel, which a caller cannot tell apart.
- **A focus a composite widget moves for an event of its part hides the ring**, also where a key
  made the event: `Dispatcher::give` sets the cause back to `Program` before it hands the made
  events on. Read in the code, not run.
- **A `Remote` can settle early where two drive one window**, as it waits for a count of events and
  not for its own. Read in the code, not run.
- **Documents that differ from the code:** `crates/palantir-core/src/ui/AGENTS.md` says two widgets
  of one id panic, and as a rule they are told apart and outlined; `ColorRamp::new` asks for stops
  in ascending order, and it sorts them; the doc of `RgbaF32`'s `FromStr` says it agrees with
  deserializing, which trims.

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
