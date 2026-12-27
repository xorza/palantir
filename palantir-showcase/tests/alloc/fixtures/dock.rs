//! A settled dock frame at a real editor's scale: three panes, two dividers, several chips per strip.
//!
//! Audits the composition: the recursive `Splitter` walk, a `TabStrip` per pane rebuilt each frame,
//! and a closed per-chip context menu.

use palantir::internals::dock_fixture::DockFixture;

use crate::harness::Audit;

#[test]
fn settled_dock_frame_alloc_free() {
    let mut dock = DockFixture::default();
    Audit::new().run(move |ui| dock.record(ui));
}
