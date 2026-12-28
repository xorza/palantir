//! The effects' tests and shared fixtures: [`loading`] covers what a load checks and what a name
//! resolves to, [`painting`] what an effect paints on a device.

use std::error;
use std::ptr;
use std::rc::Rc;
use std::time::Duration;

use glam::{UVec2, Vec2};
use half::f16;

use palantir_core::internals::{
    ContractSpec, MaterialFit, ParamsLayout, ReducedName, Ui, contract, stock,
};
use palantir_core::parts::{
    CaptureReach, ChangesSince, EffectChange, EffectId, EffectModule, EffectRegistry, KindId,
};
use palantir_core::suite_internals::{panic_probe, srgb_reference};
use palantir_core::{
    BackdropEffect, BackdropReach, Chrome, ColorEffect, Configure, EffectError, EffectName,
    EffectPaint, EffectParam, EffectParams, EffectSource, EntryMismatch, FramePaint, FrostedParams,
    GlassParams, Image, ImageHandle, Lens, Material, MaterialEffect, MotionRole, Paint,
    PaintAnimation, PaintRepeat, ParamMismatch, ParamType, Preference, PressEffect, PressParams,
    Rect, ReducedEffect, Reduction, Reductions, RgbaF32, Shape, SizeSpec, SrgbaU8, Theme,
    ThemeEffectError, UiPreferences,
};
use palantir_host::{Harness, HarnessDepth};
use palantir_render::Gpu;
use palantir_render::internals::{
    EffectCaptureDraw, EffectRead, PaintCall, headless_test_gpu, isolated_headless_test_gpu,
};
use palantir_widgets::Panel;

const fn spec(kind: KindId, params: ParamsLayout, image_slots: u8) -> ContractSpec {
    ContractSpec {
        kind,
        params,
        image_slots,
    }
}

/// The id of the app's load `n`, from 0, past the stock effects.
fn app(n: u32) -> EffectId {
    let count = stock::effects().press.len() + 2;
    EffectId(u32::try_from(count).unwrap() + n)
}

/// A ring's parameters: a vec4 and four f32s, 32 B in Rust and in WGSL.
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable, palantir_derive::EffectParams)]
#[repr(C)]
struct Ring {
    tint: [f32; 4],
    radius: f32,
    width: f32,
    edge: f32,
    r#speed: f32,
}

const RING: EffectName<Ring> = EffectName::named("ring").expect("the name fits");
const THIN_RING: EffectName<Ring> = EffectName::named("thin ring").expect("the name fits");

const RING_PARAMS: &str = "
struct Params { tint: vec4<f32>, radius: f32, width: f32, edge: f32, speed: f32 }
";

fn ring_wgsl(params: &str, entry: &str) -> String {
    format!("{params}\n{entry}")
}

const RING_ENTRY: &str = "
fn effect(input: EffectInput, params: Params) -> EffectOutput {
    return EffectOutput(params.tint, vec4<f32>(0.0));
}
";

fn ring(wgsl: impl Into<String>) -> EffectSource<Ring> {
    EffectSource::new(wgsl.into())
}

fn load(wgsl: &str) -> Result<(), EffectError> {
    EffectRegistry::default().load(RING, &ring(wgsl.to_owned()))
}

/// A blend picker's parameters: a premultiplied linear color and the blend `effect` returns.
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable, palantir_derive::EffectParams)]
#[repr(C)]
struct Blend {
    color: [f32; 4],
    mode: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

const BLEND: EffectName<Blend> = EffectName::named("blend").expect("the name fits");

const BLEND_WGSL: &str = "
struct Params { color: vec4<f32>, mode: u32, pad0: u32, pad1: u32, pad2: u32 }

fn effect(input: EffectInput, params: Params) -> EffectOutput {
    switch params.mode {
        case 0u: { return effect_over(params.color); }
        case 1u: { return effect_add(params.color); }
        case 2u: { return effect_multiply(params.color); }
        case 3u: { return effect_screen(params.color); }
        // A probe of the input: its size over 80 and its first corner, opaque.
        default: { return effect_over(vec4<f32>(input.size / 80.0, input.corners.x, 1.0)); }
    }
}
";

/// A shift's parameters: how far right a backdrop effect reads, in logical px.
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable, palantir_derive::EffectParams)]
#[repr(C)]
struct Shift {
    dx: f32,
}

const SHIFT: EffectName<Shift, BackdropEffect> = EffectName::named("shift").expect("the name fits");

/// [`SHIFT`]'s source, which reads 8 px past its shape.
fn reaching_shift() -> EffectSource<Shift, BackdropEffect> {
    EffectSource::new(SHIFT_WGSL).reach(|_| BackdropReach::Px(8.0))
}

/// What is painted `dx` px to the right, opaque.
const SHIFT_WGSL: &str = "
struct Params { dx: f32 }

fn effect(input: EffectInput, params: Params) -> EffectOutput {
    return effect_over(effect_backdrop(input.pos + vec2<f32>(params.dx, 0.0)));
}
";

mod loading;
mod painting;
