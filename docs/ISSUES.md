# Open issues

## Decide

- **Should the frame that opens a second atlas page stop paying for its shaders?** A pipeline that
  reads a list's pages is built for the pages open (`PageSlots`), at the frame that opens or closes
  one, once a set. In a run of 2,000 frames of `integration/frame/gpu/theming` that frame was the
  slowest on three hosts, 49 ms on a laptop, 23 on a handheld and 52 on a single-board computer,
  against medians of 1.3 to 6.8 ms. `gpu/AGENTS.md` records the build as a cost taken.
  - **Build the next set ahead, off the frame's thread (my pick)**: once a list's last page passes
    half full, a worker builds the pipelines over one page more, and the frame that opens it finds
    them. It removes the stall for every app. Cost: a thread, and pipelines an app that never opens
    the page does not use. Bevy builds its pipelines on a task pool this way
    ([`RenderPlugin`](https://docs.rs/bevy/latest/bevy/render/struct.RenderPlugin.html),
    `synchronous_pipeline_compilation`).
  - **Age one page's idle items once it is half full**, at twice the usual age (branch
    `perf-palantir`): the theme change then stays on one page, its slowest frame at 5.6, 5.5 and
    19.9 ms. Cost: a page an app fills with live items stalls as before, and it turns round the
    decision that nothing ages under the budget on one page, taken after a zoom lost glyphs just
    before their scale came back.
  - **Leave it**: one slow frame for each set of pages a session meets.
