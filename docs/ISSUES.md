# Open issues

- **The first showcase's Custom widget page is cut off in a narrow window.** At 1000 px wide the
  table "The authoring surface they use", in the right column, ends about 100 px past the window's
  edge, and the page does not scroll sideways.
- **Some comments cite a decision document by the wrong crate's path.** Each names
  `src/<folder>/AGENTS.md` as if it sat in its own crate, where it sits in another:
  `palantir-host`'s `window_frames/schedule/wakes.rs` (`src/ui/`), `palantir-core`'s
  `primitives/input/interaction/response.rs` (`src/widgets/`), and `palantir-render`'s
  `gpu/backdrop/mod.rs` and `draw_closed_payload/closed_effect.rs` (`src/shape/`).
- **A popup that claims nothing traps Tab.** With `Popup::click_outside(None)` and the focus on a
  control in the popup, Tab goes round the popup's own stops and never reaches what is behind it,
  and Escape does nothing.
- **A widget laid out as a `Leaf` cannot hold a child, though its docs allow one.** A child that
  draws text panics in a debug build ("`TextShapeInput::on_leaf` called on non-leaf node"). A
  release build has no such check, and the leaf takes the size of the child's text.
