# TODO

## Architecture

- accessibility through AccessKit
- prototype: build content once its size is known, no relayout

## API

- request wgpu features and limits
- register a mesh once
- custom panels: the measure half, a size from the children's; `Widget::placed` has the other
  ([proposal](proposals/custom-panels.md))
- built-in colors

## Rendering

- material for texts and strokes?
- optimal resolve strategies

## Widgets

- flexbox
- table: sortable header, virtual rows
- reorderable list: drag handle, Alt+arrows
- hover card at a point
- scroll by a finger's drag
- rich text edit ([proposal](proposals/rich-text-editor.md))
- Markdown viewer, and with it a PNG decoded on a worker: the size from its header at once, the
  texels through `stream_image`

## Measure

- `atomic/image_band` on a desktop GPU ([facts](research/2026-12-25-image-bands.md))

## Check by hand

Steps in [hand-checks.md](hand-checks.md).

- sign out, on Windows and GNOME
