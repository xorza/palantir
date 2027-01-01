# TODO

## Architecture

- accessibility through AccessKit
- prototype: build content once its size is known, no relayout
- a public way to test a widget, and one test feature ([proposal](review-suite-internals.md))

## API

- request wgpu features and limits
- register a mesh once
- built-in colors
- custom widget event API

## Rendering

- material for texts and strokes?
- optimal resolve strategies

## Widgets

- flexbox
- table: sortable header, virtual rows
- reorderable list: drag handle, Alt+arrows
- hover card at a point
- scroll by a finger's drag
- rich text edit ([facts](research/2026-11-14-text-editors.md))
- Markdown viewer, and with it a PNG decoded on a worker: the size from its header at once, the
  texels through `stream_image`

## Measure

- `atomic/image_band` on a desktop GPU ([facts](research/2026-12-25-image-bands.md))

## Check by hand

Steps in [hand-checks.md](hand-checks.md).

- sign out, on Windows and GNOME


who uses suite internals widget crate should not?
review whole suite internals decisions
