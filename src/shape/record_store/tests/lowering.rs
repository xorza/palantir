use crate::effect::effect_registry::{EffectRegistry, ResolvedMaterial};
use crate::host::harness::Harness;
use crate::internals::panic_probe;
use crate::primitives::brush::Brush;
use crate::primitives::brush::gradient::Gradient;
use crate::primitives::brush::gradient::color_ramp::ColorRamp;
use crate::primitives::brush::gradient::gradient_geometry::GradientGeometry;
use crate::primitives::brush::gradient::radial_geometry::RadialGeometry;
use crate::primitives::brush::gradient::stops::Stop;
use crate::primitives::brush::gradient::{Interpolation, Spread};
use crate::primitives::color::{self, RgbaF32};
use crate::primitives::effect::backdrop_reach::BackdropReach;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::identity::effect_id::EffectId;
use crate::primitives::math::domain;
use crate::primitives::math::lerp::Lerp;
use crate::primitives::packed::serde::LaneCodec;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::material::material_paint::MaterialPaint;
use crate::primitives::paint::paint::Paint;
use crate::primitives::paint::shadow::Shadow;
use crate::primitives::paint::shadow::ShadowKind;
use crate::primitives::reduction::{Reduction, Reductions};
use crate::shape::Shape;
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::curve_ramp::CurveRamp;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::paint::lowered_material::{LoweredMaterial, MaterialRead, WornMaterial};
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::shape::paint::lowered_ring::LoweredRing;
use crate::shape::record::ShapeRecord;
use crate::shape::record_store::RecordStore;
use crate::shape::record_store::Resolve;
use crate::shape::record_store::recorded_gradients::GradientId;
use crate::shape::sealed::DrawWith;
use crate::widget_core::widget::Widget;
use glam::UVec2;
use glam::Vec2;
use std::collections::HashSet;

fn gradient_id(store: &mut RecordStore, value: &Brush) -> GradientId {
    match store.lower_brush(value) {
        LoweredBrush::Gradient { id, .. } => id,
        LoweredBrush::Solid(_) => panic!("test gradient lowered to a solid brush"),
    }
}

fn with_corners(corners: Corners) -> Chrome {
    Chrome {
        corners,
        ..Chrome::new(RgbaF32::WHITE)
    }
}

/// The ways a `Chrome` can carry a NaN, one per field, each with the rule its check refuses it by;
/// no no-op predicate owns the question.
fn nan_chromes() -> [(&'static str, Chrome, &'static str); 4] {
    [
        (
            "corners",
            // The constructors refuse a NaN radius; a blend at a NaN weight still makes one, as
            // the floor its blend is coerced to keeps a NaN.
            with_corners(Corners::lerp(&Corners::ZERO, &Corners::all(4.0), f32::NAN)),
            <Corners as LaneCodec>::LANE_RULE,
        ),
        (
            "fill",
            Chrome::new(RgbaF32::srgba(1.0, f32::NAN, 1.0, 1.0)),
            color::CHANNEL_RULE,
        ),
        (
            "stroke",
            Chrome::new(RgbaF32::WHITE).with_border(Border::new(RgbaF32::WHITE, f32::NAN)),
            domain::LENGTH_RULE,
        ),
        (
            "shadow",
            Chrome::new(RgbaF32::WHITE).with_shadow(Shadow {
                color: RgbaF32::WHITE,
                blur: f32::NAN,
                ..Shadow::default()
            }),
            domain::LENGTH_RULE,
        ),
    ]
}

/// The three gradient kinds and a curve ramp hash apart on identical stops: each content hash
/// starts with its fill kind's word.
#[test]
fn the_three_gradient_kinds_and_a_ramp_hash_apart_on_identical_stops() {
    let mut store = RecordStore::default();
    let stops = [
        Stop::new(0.0, RgbaF32::BLACK),
        Stop::new(1.0, RgbaF32::WHITE),
    ];
    let center = Vec2::splat(0.5);
    let hashes = [
        store
            .lower_brush(&Gradient::horizontal(stops).into())
            .hash_parts()
            .payload,
        store
            .lower_brush(&Gradient::radial(center, center, stops).into())
            .hash_parts()
            .payload,
        store
            .lower_brush(&Gradient::conic(center, 0.0, stops).into())
            .hash_parts()
            .payload,
        match store.lower_ramp(&ColorRamp::new(stops)) {
            CurveRamp::Interned { hash, .. } => hash.as_u64(),
            CurveRamp::None => panic!("a ramp always interns"),
        },
    ];
    let distinct: HashSet<u64> = hashes.iter().copied().collect();
    assert_eq!(distinct.len(), 4, "{hashes:?}");
}

/// A shape's material lowers as it reads this record: through its effect over what is under it
/// (a backdrop, its fill as authored); as a plain box, its fallback in place of its fill and no
/// material, while transparency is reduced, the theme's surface for one that names none; or not at
/// all, where its effect's alternative paints nothing. A rect shape lowers the same way, where the
/// stock frost is effect 2. A fallback of nothing leaves a box nothing to paint but its border.
#[test]
fn a_material_lowers_as_it_reads() {
    let panel = RgbaF32::hex(0x204060);
    let color = panel.with_alpha8(184);
    let theme = RgbaF32::hex(0x101820).with_alpha8(200);
    let paint = Paint::from(color);
    let own = Material::frosted(20.0).with_fallback(panel);
    let themed = Material::frosted(20.0);
    let solid = |brush: LoweredBrush| match brush {
        LoweredBrush::Solid(color) => color,
        LoweredBrush::Gradient { .. } => panic!("a solid fill lowers to a solid brush"),
    };
    let id = EffectId(2);
    let mut store = RecordStore::default();
    let fallback = MaterialRead::Fallback { theme };
    let capture = MaterialRead::Capture(ResolvedMaterial {
        id,
        reach: BackdropReach::NONE,
    });
    for (worn, material, fill) in [
        (Some((&own, capture)), Some(id), color),
        (Some((&own, fallback)), None, panel),
        (Some((&themed, fallback)), None, theme),
        (None, None, color),
    ] {
        let worn = worn.map(|(material, read)| WornMaterial { material, read });
        let lowered = store.lower_paint(&paint, worn);
        assert_eq!(
            lowered.material.map(LoweredMaterial::effect),
            material,
            "{worn:?}"
        );
        assert_eq!(solid(lowered.fill), fill.to_f16(), "{worn:?}");
    }

    let effects = EffectRegistry::default();
    let reduced = Reductions {
        transparency: Reduction::Reduced,
        ..Reductions::NONE
    };
    let worn = paint.clone().with_material(own);
    let rect = |store: &mut RecordStore, reductions| {
        let resolve = Resolve {
            effects: &effects,
            reductions,
            material_fallback: theme,
        };
        store.record(
            DrawWith::<MaterialPaint>::draw(&Shape::rect(), &worn),
            resolve,
        )
    };
    for (reductions, material, fill) in
        [(Reductions::NONE, Some(id), color), (reduced, None, panel)]
    {
        let Some(ShapeRecord::Closed {
            geometry: ClosedGeometry::Box(_),
            paint:
                ClosedPaint::Fill(LoweredPaint {
                    fill: lowered,
                    material: worn,
                    ..
                }),
        }) = rect(&mut store, reductions)
        else {
            panic!("a rect lowers to a rect quad");
        };
        assert_eq!(worn.map(LoweredMaterial::effect), material);
        assert_eq!(solid(lowered), fill.to_f16());
    }

    // A fallback of nothing leaves nothing to paint but a border: no record without one.
    let clear = Material::frosted(20.0).with_fallback(Brush::TRANSPARENT);
    let bare = paint.clone().with_material(clear.clone());
    let resolve = Resolve {
        effects: &effects,
        reductions: reduced,
        material_fallback: theme,
    };
    let bordered = paint
        .with_border(Border::new(RgbaF32::WHITE, 1.0))
        .with_material(clear);
    let rect_shape = Shape::rect();
    let draw = |paint| DrawWith::<MaterialPaint>::draw(&rect_shape, paint);
    assert!(store.record(draw(&bare), resolve).is_none());
    assert!(store.record(draw(&bordered), resolve).is_some());
}

#[test]
fn chrome_lowering_keeps_an_authored_field() {
    let mut store = RecordStore::default();
    let sane = Corners::all(6.0);
    let kept = store.lower_chrome(&with_corners(sane), LoweredRing::NONE);
    assert_eq!(kept.corners, sane);
    assert_ne!(
        kept.hash,
        store
            .lower_chrome(&with_corners(Corners::ZERO), LoweredRing::NONE)
            .hash,
        "corners must still reach the chrome hash",
    );
    assert!(!kept.ring, "no ring unless one is passed");
    let band = Border::new(RgbaF32::WHITE, 2.0);
    let clear = Border::new(RgbaF32::TRANSPARENT, 2.0);
    let rings = [(band, Border::NONE), (clear, band), (band, band)]
        .map(|(outer, inner)| LoweredRing::lower(outer, inner))
        .map(|ring| store.lower_chrome(&with_corners(sane), ring));
    for (i, ringed) in rings.iter().enumerate() {
        assert!(ringed.ring, "{i}: either band flags the row");
        assert_ne!(ringed.hash, kept.hash, "{i}: the ring reaches the hash");
        for other in &rings[i + 1..] {
            assert_ne!(ringed.hash, other.hash, "{i}: each band reaches the hash");
        }
    }
    for (outer, inner) in [(clear, clear), (Border::NONE, band)] {
        assert_eq!(LoweredRing::lower(outer, inner), LoweredRing::NONE);
    }
    assert_eq!(
        LoweredRing::lower(clear, band).outer.width,
        2.0,
        "a clear outer band still insets the inner one"
    );
    // A transparent border paints nothing, but its width is the inset shadow's padding edge, so it
    // is kept.
    let clear_border = with_corners(sane).with_border(Border::new(RgbaF32::TRANSPARENT, 4.0));
    let clear = store.lower_chrome(&clear_border, LoweredRing::NONE);
    assert_eq!(clear.border.width, 4.0);
    assert!(clear.border.is_noop(), "it still paints no stroke");
    assert_ne!(
        clear.hash, kept.hash,
        "the border's width must reach the chrome hash"
    );

    let shadow = Shadow {
        color: RgbaF32::BLACK,
        offset: Vec2::new(1.0, 2.0),
        blur: 3.0,
        spread: 1.0,
        kind: ShadowKind::Drop,
    };
    let base = with_corners(sane)
        .with_border(Border::new(RgbaF32::WHITE, 1.0))
        .with_shadow(shadow);
    let with_shadow = |shadow| base.clone().with_shadow(shadow);
    let gradient: Brush = Gradient::horizontal([RgbaF32::BLACK, RgbaF32::WHITE]).into();
    let variants = [
        ("base", base.clone()),
        (
            "border color",
            base.clone().with_border(Border::new(RgbaF32::BLACK, 1.0)),
        ),
        ("fill color", base.clone().with_fill(RgbaF32::BLACK)),
        ("gradient fill", base.clone().with_fill(gradient)),
        (
            "shadow color",
            with_shadow(Shadow {
                color: RgbaF32::WHITE,
                ..shadow
            }),
        ),
        (
            "shadow offset",
            with_shadow(Shadow {
                offset: Vec2::new(2.0, 1.0),
                ..shadow
            }),
        ),
        (
            "shadow blur",
            with_shadow(Shadow {
                blur: 4.0,
                ..shadow
            }),
        ),
        (
            "shadow spread",
            with_shadow(Shadow {
                spread: 2.0,
                ..shadow
            }),
        ),
        (
            "shadow inset",
            with_shadow(Shadow {
                kind: ShadowKind::Inset,
                ..shadow
            }),
        ),
    ];
    let hashes: Vec<_> = variants
        .iter()
        .map(|(label, authored)| (*label, store.lower_chrome(authored, LoweredRing::NONE).hash))
        .collect();
    for (i, (a, ha)) in hashes.iter().enumerate() {
        for (b, hb) in &hashes[i + 1..] {
            assert_ne!(ha, hb, "`{a}` and `{b}` must hash apart");
        }
    }
}

/// `Widget::record` is the door every chrome passes, a widget built outside the crate's included:
/// a NaN in any field panics there, by its field's rule, rather than drawing quietly wrong.
#[test]
fn a_nan_chrome_field_panics_at_the_record_door() {
    for (_, authored, rule) in nan_chromes() {
        let mut h = Harness::mono(UVec2::new(40, 40));
        panic_probe::assert_panics_with(rule, || {
            h.frame(|ui| {
                Widget::leaf().record(ui, Some(&authored), |_| {});
            });
        });
    }
}

#[test]
fn gradient_interning_identity_covers_geometry_kind_spread_and_interpolation() {
    let mut store = RecordStore::default();
    let colors = [RgbaF32::hex(0x1a1a2e), RgbaF32::hex(0x4c5cdb)];
    let base = Gradient::linear(0.25, [colors[0], colors[1]]);
    let first = gradient_id(&mut store, &Brush::Gradient(base.clone()));
    assert_eq!(gradient_id(&mut store, &Brush::Gradient(base)), first);

    let changed_geometry = gradient_id(
        &mut store,
        &Gradient::linear(0.75, [colors[0], colors[1]]).into(),
    );
    assert_ne!(changed_geometry, first);

    let mut mode_ids = HashSet::new();
    for spread in [Spread::Pad, Spread::Repeat, Spread::Reflect] {
        for interpolation in [Interpolation::Oklab, Interpolation::Linear] {
            let id = gradient_id(
                &mut store,
                &Gradient::new(
                    GradientGeometry::Radial(RadialGeometry {
                        center: Vec2::splat(0.5),
                        radius: Vec2::splat(0.5),
                        spread,
                    }),
                    [colors[0], colors[1]],
                )
                .with_interpolation(interpolation)
                .into(),
            );
            assert!(
                mode_ids.insert(id),
                "spread/interpolation pair reused another pair's gradient id",
            );
        }
    }
    assert_eq!(mode_ids.len(), 6);

    let radial = gradient_id(
        &mut store,
        &Gradient::centered_radial([colors[0], colors[1]]).into(),
    );
    let conic = gradient_id(
        &mut store,
        &Gradient::centered_conic([colors[0], colors[1]]).into(),
    );
    assert!(mode_ids.contains(&radial), "padded, in Oklab");
    assert!(!mode_ids.contains(&first));
    assert!(!mode_ids.contains(&conic));
    assert_eq!(store.gradients.records.len(), 9);
}
