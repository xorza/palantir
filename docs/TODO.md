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

- widget-authoring surface
- table widget: sortable header, virtual rows over a fixed row height
- reorderable list: a drag handle and Alt+arrows
- hover card at a point for content that is not a widget
- flexbox
- custom panels
- rich text edit
- md viewer
