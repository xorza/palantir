use crate::diagnostics::DebugOverlayConfig;
use crate::effect::effect_source::EffectSource;
use crate::gpu::test_gpu::headless_test_gpu;
use crate::host::harness::Harness;
use crate::host::offscreen::{OffscreenHost, OffscreenTime};
use crate::image_registry::texture_limit::TextureLimit;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::paint::image::Image;
use crate::text::font_scope::test_internals::INTER;
use crate::text::shaper::TextShaper;
use crate::ui::Ui;
use crate::ui::record_pass::RecordPass;
use crate::ui::resources::{LoadEpochs, UiResources};
use glam::UVec2;
use std::num::NonZeroU32;

#[test]
fn the_bundle_ceiling_gates_registration_and_is_what_ui_reports() {
    let limit = TextureLimit::from_device(NonZeroU32::new(4).unwrap());
    let resources = UiResources::isolated_mono();
    assert_eq!(resources.device().texture_limit(), TextureLimit::default());
    resources.attach_device(limit);
    assert_eq!(resources.device().texture_limit(), limit);
    let ui = Ui::new(resources);
    assert_eq!(ui.max_image_dimension(), NonZeroU32::new(4));

    let accepted = ui.load_image(&image(4, 4)).unwrap();
    assert_eq!(
        ui.load_image(&image(5, 1)).unwrap_err().max_dimension,
        4,
        "an over-limit source is rejected against the bundle's ceiling",
    );
    let next = ui.load_image(&image(1, 1)).unwrap();
    assert!(
        next.id().0 > accepted.id().0,
        "a registration after a rejection still gets a fresh id",
    );
}

fn image(w: u32, h: u32) -> Image {
    Image::from_srgba8(UVec2::new(w, h), vec![0u8; (w * h * 4) as usize]).unwrap()
}

/// The sequence is process-wide, so ids are only compared against each other: another thread's
/// registration lands between two reserves here, the interleaving the one sequence must survive.
#[test]
fn no_two_texture_ids_repeat_across_hosts_or_kinds() {
    let host = UiResources::isolated_mono();
    let window = host.clone();
    let elsewhere = UiResources::isolated_mono();

    let gpu_view = TextureId::reserve();
    let first = host.load_image(&image(2, 3)).unwrap();
    let second = window.load_image(&image(4, 5)).unwrap();
    let foreign = elsewhere.load_image(&image(6, 7)).unwrap();

    let ids = [gpu_view, first.id(), second.id(), foreign.id()];
    assert!(
        ids.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "one sequence, whichever host or kind asked: {ids:?}",
    );
    assert_eq!(first.size(), UVec2::new(2, 3));
    assert_eq!(second.size(), UVec2::new(4, 5));
    assert_eq!(foreign.size(), UVec2::new(6, 7));
}

#[test]
fn dimensions_above_u16_are_preserved_without_a_gpu() {
    const WIDTH: u32 = u16::MAX as u32 + 1;
    let resources = UiResources::isolated_mono();
    let handle = resources.load_image(&image(WIDTH, 1)).unwrap();
    assert_eq!(handle.size(), UVec2::new(WIDTH, 1));
}

/// One host's settings are one value: a write through a clone reads back through the other and
/// raises the host's one repaint signal.
#[test]
fn settings_are_shared_across_clones() {
    let host = UiResources::isolated_mono();
    let ui = host.clone();
    assert_eq!(
        host.settings().debug_overlay(),
        DebugOverlayConfig::default()
    );
    let _ = ui.settings().set_debug_overlay(DebugOverlayConfig {
        damage_rect: true,
        ..DebugOverlayConfig::default()
    });
    assert!(host.settings().debug_overlay().damage_rect);
    assert!(
        host.settings().take_change(),
        "the write raises the host's repaint signal"
    );
    assert!(
        !ui.settings().take_change(),
        "and the ask lowers it for every clone"
    );
}

/// An app that loads a font or an effect it misses as it records gets the next frame, which reads
/// it, on both headless hosts, and that frame asks for none. A load between two frames is read by
/// the next one, which asks for none either.
#[test]
fn a_load_inside_a_frame_takes_the_next_one() {
    const PLAIN: &str = "fn effect(input: EffectInput) -> EffectOutput {
        return EffectOutput(vec4<f32>(1.0), vec4<f32>(0.0));
    }";
    let plain: EffectName<()> = EffectName::named("plain").unwrap();
    let load_font = |ui: &Ui| {
        ui.load_font(INTER).expect("the bundled Inter loads");
    };
    let load_effect = |ui: &Ui| ui.load_effect(plain, EffectSource::new(PLAIN)).unwrap();
    let loads: [&dyn Fn(&Ui); 2] = [&load_font, &load_effect];

    for (case, load) in loads.into_iter().enumerate() {
        let mut harness = Harness::from_resources(UiResources::isolated_text(), UVec2::splat(64));
        let gpu = headless_test_gpu();
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::new())
            .time(OffscreenTime::Manual)
            .build();
        let target = gpu.target("palantir.test.loads", UVec2::splat(64));
        let mut frame = |loads: bool| {
            let mut app = |ui: &mut Ui| {
                if loads && ui.record_pass() == RecordPass::First {
                    load(ui);
                }
            };
            let recorded = harness.step(&mut app).repaint_requested;
            (
                recorded,
                host.frame(target.as_target(), &mut app).repaint_requested,
            )
        };
        frame(false);
        assert_eq!(frame(true), (true, true), "load {case}");
        assert_eq!(frame(false), (false, false), "load {case}: read");

        load(harness.ui());
        assert!(!harness.step(|_| {}).repaint_requested, "between frames");
    }
}

/// A font load moves the font count alone and an effect load the effect count alone, each by one
/// and through any clone; a refused load moves neither.
#[test]
fn each_load_moves_its_own_epoch_by_one() {
    const PLAIN: &str = "fn effect(input: EffectInput) -> EffectOutput {
        return EffectOutput(vec4<f32>(1.0), vec4<f32>(0.0));
    }";
    let host = UiResources::isolated_text();
    let ui = Ui::new(host.clone());
    let start = host.load_epochs();

    ui.load_font(INTER).expect("the bundled Inter loads");
    let font = LoadEpochs {
        font: start.font + 1,
        ..start
    };
    assert_eq!(host.load_epochs(), font);

    let plain: EffectName<()> = EffectName::named("plain").unwrap();
    ui.load_effect(plain, EffectSource::new(PLAIN)).unwrap();
    let both = LoadEpochs {
        effect: start.effect + 1,
        ..font
    };
    assert_eq!(host.load_epochs(), both);

    assert!(ui.load_font(b"not a font").is_err());
    assert!(
        ui.load_effect(plain, EffectSource::new("fn effect("))
            .is_err()
    );
    assert_eq!(host.load_epochs(), both);
}

#[test]
fn clipboard_is_shared_within_one_host_and_isolated_between_hosts() {
    let first = UiResources::isolated_mono();
    let first_window = first.clone();
    let second_window = first;
    let second = UiResources::isolated_mono();

    first_window.clipboard().set_text("shared");

    assert_eq!(
        second_window.clipboard().text().unwrap().as_deref(),
        Some("shared")
    );
    assert_eq!(second.clipboard().text().unwrap(), None);
}
