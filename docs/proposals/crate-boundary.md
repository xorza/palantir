# A boundary the compiler holds between an app and palantir's insides

An app that depends on `palantir` cannot name or call what only palantir's crates share, and no item
carries `#[doc(hidden)]`. The choice of this shape over plain `pub`, one crate, or today's marks is
the owner's (2026-12-29).

## Today

- **The check that holds the boundary has nothing to skip any more, but no test reads its list.**
  `docs/API_SURFACE.md` ends in the types that leak through an exported signature, `(none)`: a
  change that lets one leak regenerates the file and passes.

## Decisions

- **The boundary is the facade's list of exports.** What an app cannot name it cannot call, which
  the compiler checks; Rust has no visibility between `pub(crate)` and `pub`
  ([reference](https://doc.rust-lang.org/reference/visibility-and-privacy.html)). Refused:
  `#[doc(hidden)]`, a convention that tools honor and the compiler does not
  ([cargo-semver-checks](https://predr.ag/blog/checking-semver-for-doc-hidden-items/)).
- **An app's handle is a newtype over its insides, and the inner type gives them**:
  `WindowParts::of(&window)`. As Slint's `Window(pub(crate) WindowInner)`
  ([`api.rs`](https://github.com/slint-ui/slint/blob/master/internal/core/api.rs)) and its
  `WindowInner::from_pub`
  ([`window.rs`](https://github.com/slint-ui/slint/blob/master/internal/core/window.rs)), and
  [C-NEWTYPE-HIDE](https://rust-lang.github.io/api-guidelines/future-proofing.html). Refused:
  a method that takes a token only palantir's crates can name, Slint's `InternalToken`, which stays
  among the app's methods and so keeps the mark; an extension trait, one per type and an import at
  each use; a view struct of borrowed fields, built at each access and twice, for `&` and `&mut`.
- **A handle holds all its fields in its parts**, its private ones too, so one borrow lends any two:
  the host sweeps a window's memory while it reads the forest beside it. Refused: a `Recorder` with
  its `Window` outside of its parts, which cannot lend both.
- **A rule about a plain value that only drawing or a host needs is a function of `parts`**, beside
  the ones there (`parts::corners::fit`), or a constructor of the internal type it makes
  (`FillAxis::of(&gradient)`). Core calls the same one. Refused: a parts type for each value, whose
  fields are public already.
- **A handle whose fields only its own crate reads has no parts type**: what another crate does with
  it is a function of `parts` that takes the handle, as `parts::commands::next_command(&mut
  commands)`. Refused: a parts type for each of `Commands`, `TextGlyphs` and `RenderTarget`, a type
  to learn that lends no field.
- **What no other crate's shipped code calls is `pub(crate)`**, a test of another crate reaching it
  through a public call that says the same, else through the file's `suite_internals`. One on a type
  that gets a parts type or a constructor goes with it, as a test reaches it there. The host reads a
  `Gpu`'s device through the public `Gpu::device`.
- **No mark stays**, so the rule is one a test can hold with no list of exceptions.
- **The surface check holds the boundary.** With no mark to skip, a type that leaks is in
  `docs/API_SURFACE.md`, which CI compares with the tree; a test holds that list empty.

## Plan

The batch leaves the build and the gate green.

1. **The rules.** A test beside `internals::widgets_public` holds the list of leaks in
   `docs/API_SURFACE.md` empty. The decisions of `AGENTS.md` on `parts` become the ones above, and
   this file goes.
