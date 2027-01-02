use std::cell::RefCell;
use std::num::NonZeroU32;

use glam::UVec2;

use palantir_core::internals::{INTER, Ui, panic_probe};
use palantir_core::parts::{
    ImageToken, LoadEpochs, RecordPass, TextureId, TextureLimit, UiResources, assets,
};
use palantir_core::{
    Assets, EffectName, EffectPaint, EffectSource, Image, ImageHandle, ImagePaint, Rect, Shape,
    TextShaper,
};
use palantir_host::internals::recorded_app;
use palantir_host::{Harness, OffscreenHost, OffscreenTime};
use palantir_render::internals::headless_test_gpu;

#[test]
fn the_bundle_ceiling_gates_registration_and_is_what_assets_reports() {
    let limit = TextureLimit::from_device(NonZeroU32::new(4).unwrap());
    let resources = UiResources::isolated_mono();
    assert_eq!(resources.texture_limit(), TextureLimit::default());
    resources.attach_device(limit);
    assert_eq!(resources.texture_limit(), limit);
    let mut assets = assets::new(resources);
    assert_eq!(assets.max_image_dimension(), NonZeroU32::new(4));

    let accepted = assets.load_image(&image(4, 4)).unwrap();
    assert_eq!(
        assets.load_image(&image(5, 1)).unwrap_err().max_dimension,
        4,
        "an over-limit source is rejected against the bundle's ceiling",
    );
    let next = assets.load_image(&image(1, 1)).unwrap();
    assert!(
        ImageToken::of(&next).id().0 > ImageToken::of(&accepted).id().0,
        "a registration after a rejection still gets a fresh id",
    );
}

fn image(w: u32, h: u32) -> Image {
    Image::from_srgba8(UVec2::new(w, h), vec![0u8; (w * h * 4) as usize]).unwrap()
}

/// A host's backend holds the textures of its own images alone, so a window of another refuses one
/// where it is painted, also over a rect of no size and as an image an effect binds.
#[test]
fn an_image_of_another_host_is_refused() {
    let host = || Harness::mono(UVec2::new(8, 8));
    let foreign = host().assets().load_image(&image(1, 1)).unwrap();
    let name: EffectName<()> = EffectName::named("one image").unwrap();
    let refused: [fn(&mut Ui, EffectName<()>, ImageHandle); 3] = [
        |ui, _, image| {
            ui.add_shape(Shape::rect(), ImagePaint::new(image));
        },
        |ui, _, image| {
            ui.add_shape(Shape::rect().at(Rect::ZERO), ImagePaint::new(image));
        },
        |ui, name, image| {
            ui.add_shape(Shape::rect(), EffectPaint::new(name, ()).images([image]));
        },
    ];
    for paint in refused {
        let mut h = host();
        let source = EffectSource::new(
            "fn effect(input: EffectInput) -> EffectOutput {
                return effect_over(textureSample(effect_image0, effect_sampler, vec2<f32>(0.5)));
            }",
        );
        h.assets().load_effect(name, source.image_slots(1)).unwrap();
        let own = h.assets().load_image(&image(1, 1)).unwrap();
        h.frame(|ui| paint(ui, name, own.clone()));
        panic_probe::assert_panics_with("another host loaded this image", || {
            h.frame(|ui| paint(ui, name, foreign.clone()))
        });
    }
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

    let ids = [
        gpu_view,
        ImageToken::of(&first).id(),
        ImageToken::of(&second).id(),
        ImageToken::of(&foreign).id(),
    ];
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

/// An app that loads a font or an effect it misses as it records gets the next frame, which reads
/// it, on both headless hosts, and that frame asks for none. A load between two frames is read by
/// the next one, which asks for none either.
#[test]
fn a_load_inside_a_frame_takes_the_next_one() {
    const PLAIN: &str = "fn effect(input: EffectInput) -> EffectOutput {
        return EffectOutput(vec4<f32>(1.0), vec4<f32>(0.0));
    }";
    let plain: EffectName<()> = EffectName::named("plain").unwrap();
    let load_font = |assets: &mut Assets| {
        assets.load_font(INTER).expect("the bundled Inter loads");
    };
    let load_effect = |assets: &mut Assets| {
        assets.load_effect(plain, EffectSource::new(PLAIN)).unwrap();
    };
    let loads: [&dyn Fn(&mut Assets); 2] = [&load_font, &load_effect];

    for (case, load) in loads.into_iter().enumerate() {
        let mut harness = Harness::from_resources(UiResources::isolated_text(), UVec2::splat(64));
        let gpu = headless_test_gpu();
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::new())
            .time(OffscreenTime::Manual)
            .build();
        let target = gpu.target("palantir.test.loads", UVec2::splat(64));
        let [recorder, painter] = [harness.assets(), host.assets()].map(RefCell::new);
        let mut frame = |loads: bool| {
            let app = |assets: &RefCell<Assets>, ui: &Ui| {
                if loads && ui.running_pass() == RecordPass::First {
                    load(&mut assets.borrow_mut());
                }
            };
            let recorded = harness.step(|ui| app(&recorder, ui)).repaint_requested;
            (
                recorded,
                host.frame(
                    target.as_target(),
                    &mut recorded_app(|ui: &mut Ui| app(&painter, ui)),
                )
                .repaint_requested,
            )
        };
        frame(false);
        assert_eq!(frame(true), (true, true), "load {case}");
        assert_eq!(frame(false), (false, false), "load {case}: read");

        load(&mut harness.assets());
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
    let mut assets = assets::new(host.clone());
    let start = host.load_epochs();

    assets.load_font(INTER).expect("the bundled Inter loads");
    let font = LoadEpochs {
        font: start.font + 1,
        ..start
    };
    assert_eq!(host.load_epochs(), font);

    let plain: EffectName<()> = EffectName::named("plain").unwrap();
    assets.load_effect(plain, EffectSource::new(PLAIN)).unwrap();
    let both = LoadEpochs {
        effect: start.effect + 1,
        ..font
    };
    assert_eq!(host.load_epochs(), both);

    assert!(assets.load_font(b"not a font").is_err());
    assert!(
        assets
            .load_effect(plain, EffectSource::new("fn effect("))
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
