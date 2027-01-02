# TODO

## Architecture

- accessibility through AccessKit, and with it a name for a widget that shows no text, which the
  inspector and a test find it by
- prototype: build content once its size is known, no relayout

## API

- request wgpu features and limits
- a GPU view's painter as a handle the app keeps, its resources shared by every view of it, a depth
  buffer a view, and values compared for the repaint, in place of `Rc<RefCell<painter>>` and
  `repaint(bool)`; how a pick read back from the GPU reaches the app is open
- an image handle's state as one enum, ready, uploading, lost or too large, in place of
  `is_resident`
- a paste and an opened window answer with an action, their failures included, and the closure that
  builds the app returns a `Result`
- settings of one mode as types: `zoom_config` on a scroll of both axes alone, `gap` and
  `child_align` in `RadioLook::Pip`, and no `show_with` after `icon`
- no `Recorder::expect_center`: a yes/no read through `tracked`, if a test holds Darkroom's wires on
  their ports in the frame a node changes
- a leading `icon` on `Button` and `TextEdit`, as on `RadioOption`
- a call on `Harness` and `OffscreenHost` that asks for a frame, and one that reads the clipboard's
  image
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
