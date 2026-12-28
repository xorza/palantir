//! The pixel damage oracle: a frame repainted only where damaged must equal the same frame painted
//! in full, bit for bit.
//!
//! Complements the paint-row oracle (`palantir_tests::internals::oracle`), which checks that damage
//! covers changed rows; this checks pixels, so it sees what no row describes. Each script runs
//! through two renderers: one repaints damage only, the other is told its target is lost each frame
//! and paints everything.

use std::time::Duration;

use palantir::glam::Vec2;
use palantir::internals::Ui;
use palantir::{
    Block, Chrome, Configure, FramePaint, ImageHandle, Panel, RgbaF32, SizeSpec, TranslateScale,
};
use palantir_tests::internals::oracle_scene::{self, Knobs, SCRIPTS, SURFACE};

use crate::goldens;
use crate::visual_rig::{Capture, VisualRig};

/// Record `scene` for each of `frames`, a clock and what it draws, and compare every frame: the
/// first paints whole, the second changes nothing, and each after repaints in part, else it would
/// compare a whole frame with a whole frame, but one of `escalated`, whose damage is partial and
/// whose kept pixels would be wrong.
fn compare<K: Copy>(
    name: &str,
    frames: &[(Duration, K)],
    escalated: &[usize],
    mut scene: impl FnMut(&mut Ui, K, &ImageHandle),
) {
    let mut partial = VisualRig::new(SURFACE);
    let mut full = VisualRig::new(SURFACE);
    let [partial_picture, full_picture] =
        [&partial, &full].map(|rig| oracle_scene::picture(&mut rig.host.assets()));
    for (frame, &(at, k)) in frames.iter().enumerate() {
        partial.host.set_time(at);
        full.host.set_time(at);
        let Capture {
            image: repainted,
            paint,
        } = partial.frame(|ui| scene(ui, k, &partial_picture));
        let expected = match frame {
            0 => FramePaint::Full,
            1 => FramePaint::Skip,
            _ if escalated.contains(&frame) => FramePaint::Full,
            _ => FramePaint::Partial,
        };
        assert_eq!(paint, expected, "{name}: frame {frame}");
        full.host.invalidate_target_contents();
        let painted = full.frame(|ui| scene(ui, k, &full_picture)).image;
        goldens::assert_same(&format!("{name}_frame_{frame}"), &repainted, &painted);
    }
}

#[test]
fn every_script_repaints_as_a_whole_frame_does() {
    for script in SCRIPTS {
        let frames: Vec<_> = [Knobs::BASE; 2]
            .iter()
            .chain(script.steps)
            .map(|k| (k.at, *k))
            .collect();
        // A script's step `n` is frame `n + 2`, after two base frames.
        let escalated: Vec<_> = script.escalated.iter().map(|step| step + 2).collect();
        compare(
            &format!("damage_oracle_{}", script.name),
            &frames,
            &escalated,
            oracle_scene::record,
        );
    }
}

/// At a zoom of 8 a block at (2.45, 1.45) of 5 px changes its fill beside a neighbor: its edges
/// land within half a physical pixel of their place, so the damage holds all it paints.
#[test]
fn a_zoomed_block_changes() {
    let block = |id: &'static str, at: Vec2, color: RgbaF32| {
        let block = Block::new().id_salt(id).at(at).size(5.0);
        block.chrome(Chrome::new(color))
    };
    let frames = [
        RgbaF32::srgb(0.2, 0.4, 0.8),
        RgbaF32::srgb(0.2, 0.4, 0.8),
        RgbaF32::srgb(0.9, 0.9, 0.1),
        RgbaF32::srgb(0.2, 0.4, 0.8),
    ]
    .map(|fill| (Duration::ZERO, fill));
    compare(
        "damage_oracle_a_zoomed_block_changes",
        &frames,
        &[],
        |ui, fill, _| {
            Panel::canvas()
                .id_salt("zoomed")
                .size(SizeSpec::FILL)
                .transform(TranslateScale::from_scale(8.0))
                .show(ui, |ui| {
                    block("block", Vec2::new(2.45, 1.45), fill).show(ui);
                    let neighbor = RgbaF32::srgb(0.9, 0.2, 0.2);
                    block("neighbor", Vec2::new(7.45, 1.45), neighbor).show(ui);
                });
        },
    );
}
