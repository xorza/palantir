# TODO

## Architecture

- accessibility through AccessKit
- prototype: build content once its size is known, no relayout

## API

- request wgpu features and limits
- register a mesh once
- built-in colors
- custom widget event API
- an action type for each page: `ui.map(Action::Controls, |ui| …)` runs a body whose rows give the
  page's own action, so a row needs no wrapping closure. `src/ui/AGENTS.md` refuses a map over a
  subtree as a value, which a scope is not. A standalone prototype nests, with the rows' action type
  erased in the store; its cost in the dispatcher is unmeasured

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
