//! Loading effects: the derive's layout, each refusal, replacing and refused loads, and a name used
//! with other types.

use crate::effect::tests::*;
use palantir_core::widget::ThemePart;
use palantir_core::{ColorScheme, ThemeSet};
use palantir_widgets::WidgetsTheme;

/// The derive lists each field in order with its `offset_of!` and its WGSL type: the vec4 at 0,
/// then the f32s at 16, 20, 24 and 28. A raw identifier keeps its plain name.
#[test]
fn the_derive_describes_each_field() {
    let field = |name, offset, ty| EffectParam { name, offset, ty };
    assert_eq!(
        Ring::FIELDS,
        [
            field("tint", 0, ParamType::Vec4F32),
            field("radius", 16, ParamType::F32),
            field("width", 20, ParamType::F32),
            field("edge", 24, ParamType::F32),
            field("speed", 28, ParamType::F32),
        ]
    );
    assert_eq!(<() as EffectParams>::FIELDS, []);
}

/// A matching ring loads; one with no parameters loads with a one-argument `effect`, and a
/// backdrop kind loads under the same contract. Through the `Ui` too.
#[test]
fn a_matching_effect_loads() {
    let registry = EffectRegistry::default();
    assert!(!registry.contains(RING));
    registry
        .load(RING, &ring(ring_wgsl(RING_PARAMS, RING_ENTRY)))
        .unwrap();
    assert!(registry.contains(RING));
    assert!(!registry.contains(THIN_RING));

    let plain: EffectName<()> = EffectName::named("plain").unwrap();
    let plain_wgsl = "fn effect(input: EffectInput) -> EffectOutput {
        return EffectOutput(vec4<f32>(1.0), vec4<f32>(0.0));
    }";
    registry
        .load(plain, &EffectSource::new(plain_wgsl))
        .unwrap();
    let water: EffectName<(), BackdropEffect> = EffectName::named("water").unwrap();
    registry
        .load(water, &EffectSource::new(plain_wgsl))
        .unwrap();
    assert!(registry.contains(water));

    let h = Harness::new(UVec2::new(8, 8));
    assert!(!h.assets().has_effect(RING));
    h.assets()
        .load_effect(RING, ring(ring_wgsl(RING_PARAMS, RING_ENTRY)))
        .unwrap();
    assert!(h.assets().has_effect(RING));
}

/// Each refusal is its own case.
#[test]
fn each_refusal_is_its_own_case() {
    let parse = load("fn effect(").unwrap_err();
    let EffectError::Parse(wgsl) = &parse else {
        panic!("{parse:?}");
    };
    assert!(
        wgsl.diagnostic().contains("struct EffectInput"),
        "the error at the end of the app's text prints the contract's line"
    );
    assert_eq!(
        wgsl.span(),
        None,
        "it points past the app's text, into the prelude"
    );
    assert_eq!(parse.to_string(), "the effect's WGSL does not parse");
    assert_eq!(
        error::Error::source(&parse).map(ToString::to_string),
        Some(wgsl.to_string()),
        "naga's message is the source"
    );
    assert!(error::Error::source(wgsl).is_none(), "and shows once");

    let stray = "fn effect() { let = 1.0; }";
    let EffectError::Parse(wgsl) = load(stray).unwrap_err() else {
        panic!("a stray `=` does not parse");
    };
    let span = wgsl.span().expect("the error points into the app's text");
    assert_eq!(&stray[span], "=", "{}", wgsl.diagnostic());

    // Only the second pass, over palantir's whole prelude, meets the name again; naga labels the
    // prelude's definition first, and the span is the app's.
    let shadow = format!("{RING_PARAMS}\nfn palantir_shape_point() {{}}\n{RING_ENTRY}");
    let EffectError::Parse(wgsl) = load(&shadow).unwrap_err() else {
        panic!("a name the prelude defines does not parse");
    };
    let span = wgsl.span().expect("the app's definition is labeled");
    assert_eq!(&shadow[span.clone()], "palantir_shape_point");
    assert_eq!(
        span.start,
        RING_PARAMS.len() + "\nfn ".len(),
        "{}",
        wgsl.diagnostic()
    );

    let invalid = format!(
        "{RING_PARAMS}
        @group(0) @binding(0) var<uniform> unsized_values: array<f32>;
        {RING_ENTRY}"
    );
    let validation = load(&invalid).unwrap_err();
    let EffectError::Validation(wgsl) = &validation else {
        panic!("{validation:?}");
    };
    assert!(wgsl.diagnostic().contains("unsized_values"));
    let span = wgsl.span().expect("the error points into the app's text");
    assert!(
        invalid[span].contains("unsized_values"),
        "{}",
        wgsl.diagnostic()
    );
    assert_eq!(
        validation.to_string(),
        "the effect's WGSL does not validate"
    );
    assert!(matches!(
        load(&ring_wgsl(RING_PARAMS, "fn other() {}")),
        Err(EffectError::MissingEntry)
    ));

    let entry = |entry: &str| match load(&ring_wgsl(RING_PARAMS, entry)) {
        Err(EffectError::Entry(mismatch)) => mismatch,
        other => panic!("{entry}: {other:?}"),
    };
    assert_eq!(
        entry("fn effect(input: EffectInput) -> EffectOutput { return EffectOutput(); }"),
        EntryMismatch::ArgumentCount { want: 2, got: 1 }
    );
    assert_eq!(
        entry(
            "fn effect(input: vec4<f32>, params: Params) -> EffectOutput { return EffectOutput(); }"
        ),
        EntryMismatch::Input
    );
    assert_eq!(
        entry("@fragment fn effect() -> @location(0) vec4<f32> { return vec4<f32>(); }"),
        EntryMismatch::Stage
    );
    assert_eq!(
        entry(
            "fn effect(input: EffectInput, params: f32) -> EffectOutput { return EffectOutput(); }"
        ),
        EntryMismatch::Params
    );
    assert_eq!(
        entry("fn effect(input: EffectInput, params: Params) -> vec4<f32> { return vec4<f32>(); }"),
        EntryMismatch::Output
    );

    for declared in ["override gain: f32;", "override gain: f32 = 1.0;"] {
        let error = load(&format!(
            "{declared}\n{}",
            ring_wgsl(RING_PARAMS, RING_ENTRY)
        ))
        .unwrap_err();
        assert!(
            matches!(&error, EffectError::Override { name } if name == "gain"),
            "{declared} {error:?}"
        );
        assert_eq!(
            error.to_string(),
            "the effect's WGSL declares override `gain`, which nothing sets; declare it a `const`"
        );
    }

    let slots = EffectRegistry::default().load(
        RING,
        &ring(ring_wgsl(RING_PARAMS, RING_ENTRY)).image_slots(5),
    );
    assert!(matches!(
        slots,
        Err(EffectError::TooManyImageSlots { slots: 5 })
    ));
    assert!(
        EffectRegistry::default()
            .load(
                RING,
                &ring(ring_wgsl(RING_PARAMS, RING_ENTRY)).image_slots(4)
            )
            .is_ok()
    );

    let own = format!(
        "{RING_PARAMS}
        @group(2) @binding(0) var other: texture_2d<f32>;
        {RING_ENTRY}"
    );
    let binding = load(&own).unwrap_err();
    assert!(
        matches!(&binding, EffectError::Binding { name } if name == "other"),
        "{binding:?}"
    );
    assert_eq!(
        binding.to_string(),
        "the effect's WGSL binds `other` itself, where palantir binds every resource"
    );
    // A name like a slot's binds of its own past the slots declared: neither the sampler nor
    // `effect_image0` is the contract's when no slot is declared.
    for name in ["effect_image0", "effect_sampler"] {
        let ty = if name == "effect_sampler" {
            "sampler"
        } else {
            "texture_2d<f32>"
        };
        let posing = format!(
            "{RING_PARAMS}
            @group(1) @binding(3) var {name}: {ty};
            {RING_ENTRY}"
        );
        assert!(
            matches!(load(&posing), Err(EffectError::Binding { name: got }) if got == name),
            "{name}"
        );
    }
}

/// A source of `n` image slots declares the sampler at binding 0 of group 1 and `effect_image0` to
/// `effect_image{n-1}` at bindings 1 to `n`; `effect_image2` is no name with two slots, and
/// `effect_sampler` none with no slot.
#[test]
fn image_slots_declare_their_images() {
    let params = ParamsLayout {
        fields: Ring::FIELDS,
        size: size_of::<Ring>(),
    };
    let sampling = |image: &str| {
        ring_wgsl(
            RING_PARAMS,
            &format!(
                "fn effect(input: EffectInput, params: Params) -> EffectOutput {{
                    return effect_over(textureSample({image}, effect_sampler, input.pos / input.size));
                }}"
            ),
        )
    };
    let module =
        contract::check(&sampling("effect_image1"), spec(KindId::Color, params, 2)).unwrap();
    assert_eq!(module.image_slots, 2);
    for line in [
        "@group(1) @binding(0) var effect_sampler: sampler;",
        "@group(1) @binding(1) var effect_image0: texture_2d<f32>;",
        "@group(1) @binding(2) var effect_image1: texture_2d<f32>;",
    ] {
        assert!(module.text.contains(line), "{line}");
    }
    assert!(!module.text.contains("effect_image2:"));
    assert!(matches!(
        contract::check(&sampling("effect_image2"), spec(KindId::Color, params, 2)),
        Err(EffectError::Parse(_))
    ));
    assert!(matches!(
        contract::check(&sampling("effect_image0"), spec(KindId::Color, params, 0)),
        Err(EffectError::Parse(_))
    ));
}

/// The parameter struct against `Ring`, one departure each: a member short, renamed, moved by
/// `@align(32)`, retyped, and a span grown by `@size(16)` on the last, from 32 B to 48 B.
#[test]
fn each_parameter_departure_names_itself() {
    let layout = |params: &str| match load(&ring_wgsl(params, RING_ENTRY)) {
        Err(EffectError::ParamLayout(mismatch)) => mismatch,
        other => panic!("{params}: {other:?}"),
    };
    assert_eq!(
        layout("struct Params { tint: vec4<f32>, radius: f32, width: f32, edge: f32 }"),
        ParamMismatch::FieldCount { wgsl: 4, rust: 5 }
    );
    assert_eq!(
        layout(
            "struct Params { tint: vec4<f32>, radius: f32, thickness: f32, edge: f32, speed: f32 }"
        ),
        ParamMismatch::Name {
            idx: 2,
            wgsl: "thickness".to_owned(),
            rust: "width",
        }
    );
    assert_eq!(
        layout(
            "struct Params { tint: vec4<f32>, @align(32) radius: f32, width: f32, edge: f32, speed: f32 }"
        ),
        ParamMismatch::Offset {
            name: "radius",
            wgsl: 32,
            rust: 16,
        }
    );
    assert_eq!(
        layout("struct Params { tint: vec4<f32>, radius: u32, width: f32, edge: f32, speed: f32 }"),
        ParamMismatch::Type {
            name: "radius",
            rust: ParamType::F32,
        }
    );
    assert_eq!(
        layout(
            "struct Params { tint: vec4<f32>, radius: f32, width: f32, edge: f32, @size(16) speed: f32 }"
        ),
        ParamMismatch::Size { wgsl: 48, rust: 32 }
    );
    assert_eq!(
        EffectError::ParamLayout(ParamMismatch::Type {
            name: "radius",
            rust: ParamType::F32,
        })
        .to_string(),
        "the parameter struct types `radius` other than the Rust field's `f32`"
    );
}

/// 260 B of parameters, past the 256 B an instance holds, is refused before the WGSL is read.
/// Whether `effect` takes parameters follows `U`'s bytes, not its field list: 16 B listed as no
/// fields want a second argument.
#[test]
fn parameters_past_the_limit_are_refused() {
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    #[repr(C)]
    struct Huge {
        data: [u32; 65],
    }
    impl EffectParams for Huge {
        const FIELDS: &'static [EffectParam] = &[];
    }
    #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    #[repr(C)]
    struct Unlisted {
        data: [u32; 4],
    }
    impl EffectParams for Unlisted {
        const FIELDS: &'static [EffectParam] = &[];
    }
    let huge: EffectName<Huge> = EffectName::named("huge").unwrap();
    let refused = EffectRegistry::default().load(huge, &EffectSource::new("not read"));
    assert!(matches!(
        refused,
        Err(EffectError::ParamsTooLarge { size: 260 })
    ));
    let message = refused.unwrap_err().to_string();
    assert_eq!(
        message,
        "the parameters are 260 B, past the 256 B an instance holds"
    );

    let unlisted: EffectName<Unlisted> = EffectName::named("unlisted").unwrap();
    let one_argument = "fn effect(input: EffectInput) -> EffectOutput { return EffectOutput(); }";
    let refused = EffectRegistry::default().load(unlisted, &EffectSource::new(one_argument));
    assert!(
        matches!(
            refused,
            Err(EffectError::Entry(EntryMismatch::ArgumentCount {
                want: 2,
                got: 1
            }))
        ),
        "{refused:?}"
    );

    let source = EffectSource::<Huge>::new("x").power_saver(ReducedEffect::Nothing);
    assert!(format!("{source:?}").contains("Nothing"));
    assert_eq!(
        ReducedEffect::Other(huge),
        ReducedEffect::<Huge>::Other(huge)
    );
    assert_ne!(ReducedEffect::<Huge>::Same, ReducedEffect::Nothing);
}

/// A backdrop effect's reach is its source's over each paint's own parameters: `|dx|` here, 3 and
/// 7. A color effect keeps none.
#[test]
fn a_backdrop_effects_reach_is_its_sources_over_each_paints_parameters() {
    let registry = EffectRegistry::default();
    registry
        .load(
            SHIFT,
            &EffectSource::new(SHIFT_WGSL).reach(|shift: &Shift| BackdropReach::Px(shift.dx.abs())),
        )
        .unwrap();
    let id = registry.id_of_name(SHIFT);
    let reach = |dx: f32| registry.reach_of(id, bytemuck::bytes_of(&Shift { dx }));
    assert_eq!(reach(-3.0), BackdropReach::Px(3.0));
    assert_eq!(reach(7.0), BackdropReach::Px(7.0));
    registry
        .load(RING, &ring(ring_wgsl(RING_PARAMS, RING_ENTRY)))
        .unwrap();
    let ring_id = registry.id_of_name(RING);
    panic_probe::assert_panics_with("a backdrop effect keeps its reach", || {
        registry.reach_of(ring_id, &[0; 32])
    });
}

/// A second load under a name replaces the first, its power-saver alternative with it; a failed
/// reload leaves the effect loaded before.
#[test]
fn a_load_replaces_and_a_refused_reload_keeps_the_last() {
    let registry = EffectRegistry::default();
    let valid = ring_wgsl(RING_PARAMS, RING_ENTRY);
    registry.load(RING, &ring(valid.clone())).unwrap();
    assert_eq!(registry.power_saver_of(RING), Some(ReducedName::Same));
    registry.load(THIN_RING, &ring(valid.clone())).unwrap();
    let thin = ReducedName::Other(registry.id_of_name(THIN_RING));
    registry
        .load(
            RING,
            &ring(valid).power_saver(ReducedEffect::Other(THIN_RING)),
        )
        .unwrap();
    assert_eq!(registry.power_saver_of(RING), Some(thin));

    let refused = registry.load(
        RING,
        &ring("fn effect(").power_saver(ReducedEffect::Nothing),
    );
    assert!(matches!(refused, Err(EffectError::Parse(_))));
    assert!(registry.contains(RING));
    assert_eq!(
        registry.power_saver_of(RING),
        Some(thin),
        "the effect before the refused reload"
    );
}

/// A reload of an effect that is wanted built has its new alternative built too, so the first press
/// under reduced power finds it: the store reads the reload and the one new want. An effect
/// nothing wants waits for its first paint, and its alternative with it.
#[test]
fn reloading_a_wanted_effect_wants_its_new_alternative() {
    #[derive(Debug, PartialEq, Eq)]
    enum Read {
        Loaded(EffectId),
        Wanted(EffectId),
    }
    let source = || ring(ring_wgsl(RING_PARAMS, RING_ENTRY));
    for want in [true, false] {
        let registry = EffectRegistry::default();
        let drain = || {
            let mut read = Vec::new();
            registry.drain_changes(ChangesSince::LastRead, |change| {
                read.push(match change {
                    EffectChange::Loaded { id, .. } => Read::Loaded(id),
                    EffectChange::Wanted(id) => Read::Wanted(id),
                });
            });
            read
        };
        registry.load(RING, &source()).unwrap();
        registry.load(THIN_RING, &source()).unwrap();
        if want {
            registry.want(RING);
        }
        drain();
        registry
            .load(RING, &source().power_saver(ReducedEffect::Other(THIN_RING)))
            .unwrap();
        let mut expected = vec![Read::Loaded(registry.id_of_name(RING))];
        if want {
            expected.push(Read::Wanted(registry.id_of_name(THIN_RING)));
        }
        assert_eq!(drain(), expected, "wanted: {want}");
    }
}

/// A reload keeps the count of images, as every paint of the name binds it: one of another count
/// panics at the load with both counts, and a material over the effect paints on.
#[test]
fn a_reload_keeps_the_image_count() {
    let ours = EffectName::<FrostedParams, BackdropEffect>::named("ours").unwrap();
    let source = || {
        EffectSource::new(concat!(
            include_str!("../../../../palantir-core/src/effect/stock/material.wgsl"),
            include_str!("../../../../palantir-core/src/effect/stock/frosted.wgsl")
        ))
    };
    let mut h = Harness::mono(UVec2::new(8, 8));
    h.assets().load_effect(ours, source()).unwrap();
    panic_probe::assert_panics_with(
        "effect `ours` was loaded with 0 images and is loaded again with 1",
        || h.assets().load_effect(ours, source().image_slots(1)),
    );
    let mut painted = false;
    h.frame(|ui| {
        let glazed = Paint::NONE.with_material(Material::new(ours, FrostedParams::DEFAULT));
        painted = ui.add_shape(Shape::rect(), glazed).is_recorded();
    });
    assert!(painted);
}

/// Every registry holds the stock ripples, the sparkle saving power with the flat one, and no app
/// load takes a name in their prefix, valid source or not.
#[test]
fn the_stock_ripples_hold_their_reserved_names() {
    let registry = EffectRegistry::default();
    assert!(registry.contains(EffectName::RIPPLE));
    assert_eq!(
        registry.power_saver_of(EffectName::RIPPLE),
        Some(ReducedName::Same)
    );
    assert_eq!(
        registry.power_saver_of(EffectName::SPARKLE),
        Some(ReducedName::Other(registry.id_of_name(EffectName::RIPPLE)))
    );
    let reserved = EffectName::<Ring>::named("palantir.ring").unwrap();
    let refused = registry.load(reserved, &ring(ring_wgsl(RING_PARAMS, RING_ENTRY)));
    assert!(
        matches!(refused, Err(EffectError::ReservedName)),
        "{refused:?}"
    );
    assert_eq!(
        refused.unwrap_err().to_string(),
        "the effect's name starts with `palantir.`, which palantir's stock effects hold"
    );
    assert!(!registry.contains(reserved));
    let ripple = EffectName::<PressParams>::named("palantir.ripple").unwrap();
    assert!(matches!(
        registry.load(ripple, &EffectSource::new("fn effect(")),
        Err(EffectError::ReservedName)
    ));
    assert_eq!(registry.epoch(), 4, "the four stock loads alone");
}

/// The stock effects are checked once a process, each holding the module its source's check makes.
#[test]
fn the_stock_effects_are_checked_once_as_an_apps_are() {
    let effects = stock::effects();
    assert!(ptr::eq(effects, stock::effects()), "one check a process");
    let check = |module: &EffectModule, checked: Result<EffectModule, EffectError>| {
        assert_eq!(*module, checked.expect("a stock effect meets the contract"));
    };
    for press in &effects.press {
        check(&press.module, EffectModule::of(&press.source));
    }
    check(
        &effects.frosted.module,
        EffectModule::of(&effects.frosted.source),
    );
    check(
        &effects.glass.module,
        EffectModule::of(&effects.glass.source),
    );
}

const RIPPLE_WGSL: &str = concat!(
    include_str!("../../../../palantir-core/src/effect/stock/press.wgsl"),
    "fn effect(input: EffectInput, params: Params) -> EffectOutput {
        return effect_over(params.color);
    }"
);

/// A theme makes only faces that shape, its press slots name only loaded effects over
/// `PressParams`, and its chromes' materials only backdrop effects over `f32` lanes; a refusal
/// names the theme's name and keeps the theme held before.
#[test]
fn a_theme_names_only_loaded_effects() {
    let mut h = Harness::mono(UVec2::new(16, 16));
    h.assets()
        .load_effect(BLEND, EffectSource::new(BLEND_WGSL))
        .unwrap();
    let scheme = h.ui().color_scheme();
    let held = h.ui().scheme_theme(scheme).clone();
    let naming = |name: &str| {
        let mut theme = Theme::stock(scheme);
        theme.widgets.menu.item.defaults.press = Some(PressEffect {
            effect: EffectName::named(name).unwrap(),
            color: RgbaF32::WHITE,
            highlight: RgbaF32::WHITE,
            enter: Duration::ZERO,
            exit: Duration::ZERO,
        });
        theme
    };
    let missing = EffectName::named("missing").unwrap();
    assert_eq!(
        h.set_scheme_theme(scheme, naming("missing")),
        Err(ThemeError::UnloadedPress(missing))
    );
    assert_eq!(
        ThemeError::UnloadedPress(missing).to_string(),
        "the theme's press effect `missing` is not loaded"
    );
    let blend = EffectName::named(BLEND.name()).unwrap();
    assert_eq!(
        h.set_scheme_theme(scheme, naming(BLEND.name())),
        Err(ThemeError::NotPress(blend))
    );
    assert_eq!(
        ThemeError::NotPress(blend).to_string(),
        "the theme's press effect `blend` is not a color effect over `PressParams`"
    );
    // A slot's material is checked as a press slot is: a name nothing loaded, a color effect, and
    // parameters of another lane count are refused, in the tooltip's slot and the modal's scrim
    // alike; the stock glass is a material.
    let wearing = |name: &str| {
        let mut theme = Theme::stock(scheme);
        let material = EffectName::<(), BackdropEffect>::named(name).unwrap();
        theme.widgets.tooltip.material = Some(Material::new(material, ()));
        theme
    };
    let missing_material = MaterialEffect::new(
        EffectName::<(), BackdropEffect>::named("missing").unwrap(),
        (),
    );
    assert_eq!(
        h.set_scheme_theme(scheme, wearing("missing")),
        Err(ThemeError::UnloadedMaterial(missing_material))
    );
    assert_eq!(
        ThemeError::UnloadedMaterial(missing_material).to_string(),
        "the theme's material effect `missing` is not loaded"
    );
    let mut scrimmed = Theme::stock(scheme);
    scrimmed.widgets.modal.scrim_material = Some(Material::new(
        EffectName::<(), BackdropEffect>::named("missing").unwrap(),
        (),
    ));
    assert_eq!(
        h.set_scheme_theme(scheme, scrimmed),
        Err(ThemeError::UnloadedMaterial(missing_material))
    );
    let blend_material = MaterialEffect::new(
        EffectName::<(), BackdropEffect>::named(BLEND.name()).unwrap(),
        (),
    );
    assert_eq!(
        h.set_scheme_theme(scheme, wearing(BLEND.name())),
        Err(ThemeError::NotMaterial(blend_material))
    );
    assert_eq!(
        ThemeError::NotMaterial(blend_material).to_string(),
        "the theme's material effect `blend` is not a backdrop effect over at most 8 f32 lanes \
         that binds no image"
    );
    let frosted = MaterialEffect::new(
        EffectName::<(), BackdropEffect>::named("palantir.frosted").unwrap(),
        (),
    );
    assert_eq!(
        h.set_scheme_theme(scheme, wearing("palantir.frosted")),
        Err(ThemeError::MaterialParams {
            effect: frosted,
            want: 2,
            got: 0
        })
    );
    assert_eq!(
        ThemeError::MaterialParams {
            effect: frosted,
            want: 2,
            got: 0
        }
        .to_string(),
        "the theme's material effect `palantir.frosted` takes 2 parameter lanes, and its \
         material holds 0"
    );
    // Leading by a millionth is a factor a file may hold, and 1.4e-5 px over the ambient 14.
    let mut tight = Theme::stock(scheme);
    let disabled = &mut tight.widgets.button.unselected.disabled.text;
    disabled.line_height_factor = Some(0.000001);
    let refused = ThemeError::Face {
        font_size: 14.0,
        line_height_factor: 0.000001,
    };
    assert_eq!(h.set_scheme_theme(scheme, tight), Err(refused));
    assert_eq!(
        refused.to_string(),
        "the theme shapes text at 14 px, a line 0.000001 times as high: \
         font size and line height must be finite and above the UI epsilon"
    );
    assert_eq!(*h.ui().scheme_theme(scheme), held, "the theme before stays");
    let mut glassy = Theme::stock(scheme);
    glassy.widgets.tooltip.material = Some(Material::glass(Lens::WINDOW_GLASS));
    h.set_scheme_theme(scheme, glassy).unwrap();

    h.set_scheme_theme(scheme, naming("palantir.sparkle"))
        .unwrap();
    let ours = EffectName::<PressParams>::named("ours").unwrap();
    h.assets()
        .load_effect(ours, EffectSource::new(RIPPLE_WGSL))
        .unwrap();
    h.set_scheme_theme(scheme, naming("ours")).unwrap();
    assert_eq!(
        h.ui_mut()
            .theme_part::<WidgetsTheme>()
            .menu
            .item
            .defaults
            .press
            .map(|press| press.effect),
        Some(ours)
    );
}

/// A part no theme gave, whose stock look presses by an effect nobody loaded.
#[derive(Clone, Debug, PartialEq, palantir_derive::Lerp, palantir_derive::ThemeSlots)]
struct Unloaded {
    #[animate(snap)]
    press: Option<PressEffect>,
}

impl ThemePart for Unloaded {
    fn stock(_: ColorScheme) -> Self {
        Self {
            press: Some(PressEffect {
                effect: EffectName::named("missing").unwrap(),
                color: RgbaF32::WHITE,
                highlight: RgbaF32::WHITE,
                enter: Duration::ZERO,
                exit: Duration::ZERO,
            }),
        }
    }
}

/// No load checks a stock part, so the frame that first reads one naming no loaded effect panics,
/// where nothing pressed it yet.
#[test]
fn a_stock_part_that_names_no_loaded_effect_panics_as_it_is_read() {
    let mut h = Harness::mono(UVec2::new(16, 16));
    h.frame(|_| {});
    panic_probe::assert_panics_with("no effect is loaded under `missing`", || {
        h.frame(|ui| _ = ui.theme_part::<Unloaded>());
    });
}

/// An app's part whose slots are never left out, beside fields palantir cannot ask what they hold.
#[derive(Clone, Debug, PartialEq, palantir_derive::Lerp, palantir_derive::ThemeSlots)]
struct Worn {
    material: Material,
    #[animate(snap)]
    press: PressEffect,
    #[slots(skip)]
    #[animate(snap)]
    cols: u32,
    #[slots(skip)]
    #[animate(snap)]
    ink: Option<RgbaF32>,
}

impl ThemePart for Worn {
    fn stock(_: ColorScheme) -> Self {
        Self {
            material: Material::glass(Lens::WINDOW_GLASS),
            press: PressEffect {
                effect: EffectName::named("palantir.sparkle").unwrap(),
                color: RgbaF32::WHITE,
                highlight: RgbaF32::WHITE,
                enter: Duration::ZERO,
                exit: Duration::ZERO,
            },
            cols: 3,
            ink: None,
        }
    }
}

/// A load checks a slot with no `Option` around it as it does one that may be empty.
#[test]
fn a_load_checks_the_bare_slots_of_a_part() {
    let h = Harness::mono(UVec2::new(16, 16));
    let scheme = ColorScheme::Dark;
    let stock = Worn::stock(scheme);
    let load = |worn: Worn| {
        let set = ThemeSet::from(Theme::stock(scheme)).with(worn);
        h.assets().load_theme(set).map(|_| ())
    };
    assert_eq!(load(stock.clone()), Ok(()));

    let press = EffectName::named("missing").unwrap();
    let mut pressed = stock.clone();
    pressed.press.effect = press;
    assert_eq!(load(pressed), Err(ThemeError::UnloadedPress(press)));

    let missing = EffectName::<(), BackdropEffect>::named("missing").unwrap();
    let mut dressed = stock;
    dressed.material = Material::new(missing, ());
    assert_eq!(
        load(dressed),
        Err(ThemeError::UnloadedMaterial(MaterialEffect::new(
            missing,
            ()
        )))
    );
}

/// A name keeps the parameter type and kind it loaded with: naming it with others, to load or to
/// ask, panics, and so does a power-saver alternative loaded with other types.
#[test]
fn a_name_used_with_other_types_panics() {
    let registry = EffectRegistry::default();
    registry
        .load(RING, &ring(ring_wgsl(RING_PARAMS, RING_ENTRY)))
        .unwrap();
    let untyped: EffectName<()> = EffectName::named("ring").unwrap();
    panic_probe::assert_panics_with("effect `ring` was loaded as", || registry.contains(untyped));
    let backdrop: EffectName<Ring, BackdropEffect> = EffectName::named("ring").unwrap();
    panic_probe::assert_panics_with("BackdropEffect", || {
        registry.load(backdrop, &EffectSource::new("not read"))
    });
    let same: EffectName<Ring, ColorEffect> = EffectName::named("ring").unwrap();
    assert!(registry.contains(same));

    let mut h = Harness::new(UVec2::new(8, 8));
    let params = Ring {
        tint: [1.0; 4],
        radius: 0.0,
        width: 0.0,
        edge: 0.0,
        r#speed: 0.0,
    };
    panic_probe::assert_panics_with("no effect is loaded under `ring`", || {
        h.frame(|ui| {
            ui.add_shape(Shape::rect(), EffectPaint::new(RING, params));
        });
    });

    let untyped_thin: EffectName<()> = EffectName::named("thin ring").unwrap();
    let plain = "fn effect(input: EffectInput) -> EffectOutput { return EffectOutput(); }";
    registry
        .load(untyped_thin, &EffectSource::new(plain))
        .unwrap();
    panic_probe::assert_panics_with("effect `thin ring` was loaded as", || {
        registry.load(
            RING,
            &ring(ring_wgsl(RING_PARAMS, RING_ENTRY)).power_saver(ReducedEffect::Other(THIN_RING)),
        )
    });
}

/// A material's effect is a backdrop effect that binds no image, over f32 lanes that fit a
/// material; one that binds an image loads but no material wears it.
#[test]
fn a_material_effect_is_a_backdrop_effect_over_lanes() {
    let registry = EffectRegistry::default();
    let pictured = EffectName::<(), BackdropEffect>::named("pictured").unwrap();
    registry
        .load(
            pictured,
            &EffectSource::new(
                "fn effect(input: EffectInput) -> EffectOutput {
                    return effect_over(effect_backdrop(input.pos));
                }",
            )
            .image_slots(1),
        )
        .unwrap();
    let ours = EffectName::<FrostedParams, BackdropEffect>::named("ours").unwrap();
    registry
        .load(
            ours,
            &EffectSource::new(concat!(
                include_str!("../../../../palantir-core/src/effect/stock/material.wgsl"),
                include_str!("../../../../palantir-core/src/effect/stock/frosted.wgsl")
            )),
        )
        .unwrap();
    for (effect, want) in [
        (MaterialEffect::new(pictured, ()), MaterialFit::NotMaterial),
        (
            MaterialEffect::new(
                EffectName::<(), BackdropEffect>::named("unloaded").unwrap(),
                (),
            ),
            MaterialFit::Unloaded,
        ),
        (
            MaterialEffect::new(EffectName::FROSTED, FrostedParams::DEFAULT),
            MaterialFit::Lanes(2),
        ),
        (
            MaterialEffect::new(EffectName::GLASS, GlassParams::new(Lens::WINDOW_GLASS)),
            MaterialFit::Lanes(7),
        ),
        (
            MaterialEffect::new(ours, FrostedParams::DEFAULT),
            MaterialFit::Lanes(2),
        ),
    ] {
        assert_eq!(registry.material_fit(effect), want, "{effect:?}");
    }
}

/// `effect_backdrop` is a backdrop effect's alone: the same text fails to parse as a color effect.
#[test]
fn only_a_backdrop_effect_reads_what_is_under_it() {
    let params = ParamsLayout {
        fields: Shift::FIELDS,
        size: size_of::<Shift>(),
    };
    let module = contract::check(SHIFT_WGSL, spec(KindId::Backdrop, params, 0)).unwrap();
    assert_eq!(module.kind, KindId::Backdrop);
    assert!(matches!(
        contract::check(SHIFT_WGSL, spec(KindId::Color, params, 0)),
        Err(EffectError::Parse(_))
    ));
}
