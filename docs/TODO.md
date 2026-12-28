# TODO

## Architecture

- accessibility through AccessKit
- prototype: build content once its size is known, no relayout
- built-in widgets on the public API alone
- split into crates: core, renderer, host, widgets

## API

- request wgpu features and limits
- register a mesh once
- widget authoring
- custom panels
- built-in colors

## Rendering

- material for texts and strokes?
- optimal resolve strategies
- shrink upload staging after a burst ([facts](research/2026-12-24-upload-staging.md))
- Direct3D 12 through DXC, if it avoids the FXC bug

## Widgets

- flexbox
- table: sortable header, virtual rows
- reorderable list: drag handle, Alt+arrows
- hover card at a point
- scroll by a finger's drag
- rich text edit ([proposal](proposals/rich-text-editor.md))
- Markdown viewer

## Measure

- `atomic/image_band` on a desktop GPU ([facts](research/2026-12-25-image-bands.md))
- README frame table: Raspberry Pi 5, Steam Deck, NVIDIA laptop

## Check by hand

Steps in [hand-checks.md](hand-checks.md).

- composing text across two fields, on Windows
- Alt chords typed with Option, on macOS
- sign out, on Windows and GNOME


fn is_busy(&self) -> bool {
        false
    }


Smaller cleanups to do along the way

- Each on_click closure is wrapped in two more inside palantir. Typed rows need neither, and seven "wrong edge" panics go too.
- Seven focus commands are boxed closures and can be plain enum cases.
- Two handlers only pass an event on to the parent widget. A "forward" route can replace them.
