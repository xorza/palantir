# Open issues

- **The first showcase's Custom widget page is cut off in a narrow window.** At 1000 px wide the
  table "The authoring surface they use", in the right column, ends about 100 px past the window's
  edge, and the page does not scroll sideways.
- **Some comments cite a decision document by the wrong crate's path.** Each names
  `src/<folder>/AGENTS.md` as if it sat in its own crate, where it sits in another:
  `palantir-host`'s `window_frames/schedule/wakes.rs` (`src/ui/`), `palantir-core`'s
  `primitives/input/interaction/response.rs` (`src/widgets/`), and `palantir-render`'s
  `gpu/backdrop/mod.rs` and `draw_closed_payload/closed_effect.rs` (`src/shape/`).

## Decide

- **How does a theme part hold a field of a type palantir gives no `ThemeSlots`?** The derive asks
  it of each field, and an app cannot implement it for a type of another crate, by the orphan rule
  (E0117): a `u32`, a `String`, an `Option<RgbaF32>` or a `Material` with no `Option` does not
  compile in a part, where `Lerp` takes one under `#[animate(snap)]`. Each option but the first
  changes the public API.
  - Leave it: the app wraps the field in a type of its own. The stock parts and Darkroom's need none
    today.
  - `#[slots(none)]` on a field, which the derive then skips, as `#[animate(snap)]` does for `Lerp`
    and `#[serde(skip)]` for serde. Costs an attribute, and a field marked so by mistake goes
    unchecked. **My pick**, once a part needs it: it covers every type at once.
  - An impl for each std scalar and `Option<T: ThemeSlots>`. Costs a list that never ends, and still
    leaves out a type of a third crate.
