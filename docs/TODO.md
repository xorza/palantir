- wgpu features and limits request public api
- mesh once registrations
- audit platform dependent behavior
- audit redraws and releayouts and repaints
- upload staging that shrinks after a burst, as "Scratch decays" of `src/gpu/AGENTS.md` asks:
  `UploadStaging`'s belt keeps every 1 MiB chunk, so a frame of many small uploads, as a first frame
  full of new glyphs, holds its chunks for the window's life. `StagingBelt::discard_free_chunks`
  does not shrink it: in wgpu 31.0.1 it frees only where the belt grew since the last call, and of
  32 chunks a burst made it freed none over five calls, each after 120 frames of one chunk.

- build-in colors
- optimal resolve strategies
- material for texts and strokes?

- accessibility: role, name, value and actions on each node, through AccessKit
- prototype: content built once its size is known, in place of a relayout
- typed actions, handled once after the record and the open edit's commit
- Direct3D 12 through DXC, if it avoids the FXC bug
- drop the compute shader requirement, if nothing needs it
- split into crates: core, renderer, host, widgets
- built-in widgets on the public API alone

- widget-authoring surface
- table widget: sortable header, virtual rows over a fixed row height
- reorderable list: a drag handle and Alt+arrows
- hover card at a point for content that is not a widget
- flexbox
- custom panels
- rich text edit
- a pan of a scroll by a finger's drag
- md viewer

- check for infinite redrawloop

- the README's frame table on the Raspberry Pi 5, the Steam Deck and an NVIDIA laptop: their numbers
  were of the first showcase's screen, and went with it

- check by hand, as no test can:
  - the bench `atomic/image_band` on a desktop GPU
    (`docs/research/2026-12-25-image-bands.md`)
  - composing in one field, then clicking another, on Windows
  - an Alt chord typed with Option on macOS, on a layout whose Option composes: Option+Z fires
    Alt+Z, and the text still comes through; on a US and a German layout, Option+Shift+/ and
    Option+Shift+7 fire a chord on the character Shift types there, and Option+Shift+E one on E
  - a real sign out, on Windows and on GNOME, with an app that sleeps 2 s and 500 ms in its `Drop` and
    then writes a file: the file is there. Played by a script, the messages of a Windows sign out and
    the portal's end of a session leave it there
