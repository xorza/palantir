# Open issues

- **The first showcase's Custom widget page is cut off in a narrow window.** At 1000 px wide the
  table "The authoring surface they use", in the right column, ends about 100 px past the window's
  edge, and the page does not scroll sideways.
- **Some comments cite a decision document by the wrong crate's path.** Each names
  `src/<folder>/AGENTS.md` as if it sat in its own crate, where it sits in another:
  `palantir-host`'s `window_frames/schedule/wakes.rs` (`src/ui/`), `palantir-core`'s
  `primitives/input/interaction/response.rs` (`src/widgets/`), and `palantir-render`'s
  `gpu/backdrop/mod.rs` and `draw_closed_payload/closed_effect.rs` (`src/shape/`).
