//! Palantir's derive macros. `Lerp` blends a struct fieldwise; `Animatable` adds the spring
//! arithmetic, where animated fields forward to their own impls and `#[animate(snap)]` and
//! `#[animate(lerp_only)]` fields take the target at once in motion. A snap field switches halfway
//! through a `lerp`; a `lerp_only` field blends there.

mod animatable;
mod effect_params;
mod lerp;
mod options;
mod soa;
mod theme_slots;

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

/// `#[derive(Lerp)]` on a struct with named fields: `lerp` returns either end exactly at `t` of 0
/// or 1 and blends each field through its own `Lerp` between them. `lerp_into` does the same in
/// place, so a nested value copies none of its ends.
///
/// Field attributes:
/// - `#[animate(snap)]`, a value with no blend: `lerp` takes `a`'s below `t = 0.5` and `b`'s
///   from it, as Flutter's `ThemeData.lerp` and CSS's discrete animation type switch.
/// - `#[animate(lerp_only)]` blends as an unmarked field does; it matters to `Animatable`.
///
/// Struct attributes:
/// - `#[animate(coerce = PATH)]` names a `fn(&mut Self)` that `lerp` and `lerp_into` run on the
///   blend, past the exact ends: for a value with a floor, as a width a curve overshooting below
///   zero would leave negative. `Animatable` runs it on `from_motion` too.
#[proc_macro_derive(Lerp, attributes(animate))]
pub fn derive_lerp(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    lerp::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[derive(Animatable)]` on a struct with named fields: the arithmetic of a motion, field by
/// field.
/// `to_motion` and `from_motion` forward to each animated field, so a struct of colors springs in
/// premultiplied Oklab as its colors do.
///
/// Field attributes, one at most of `snap` and `lerp_only`:
/// - `#[animate(snap)]` takes the target at once in motion, as its arithmetic keeps `self`, and
///   the magnitude excludes it. `zero` is its `Default`.
/// - `#[animate(lerp_only)]`, a value that blends in `lerp` but takes the target at once in
///   motion, as a snap field does: for one whose every step costs work a fade should not pay, as a
///   font size reshapes its text. `zero` is its own.
/// - `#[animate(settle_eps = EXPR)]` on an animated field: its settle tolerance in its own unit,
///   where its type's is unit-free, as a width in pixels held in an `f32`.
///
/// Struct attributes:
/// - `#[animate(coerce = PATH)]`, as `Lerp` reads it: `from_motion` runs it on the value it
///   returns, so a spring or an eased motion that overshoots lands in the value's domain.
#[proc_macro_derive(Animatable, attributes(animate))]
pub fn derive_animatable(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    animatable::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[derive(ThemeSlots)]` on a theme part, a struct with named fields: it visits the text, press
/// and material slots of every field in field order, each through the field type's own
/// `ThemeSlots`, so a field whose type has none fails to compile, as serde's derives ask of each
/// field.
///
/// Field attributes:
/// - `#[slots(skip)]` leaves the field out, for one that holds no slot and whose type, of another
///   crate, has no `ThemeSlots`: a `u32`, a `String`. A slot in it is not checked, scaled or blended
///   from the ambient text.
#[proc_macro_derive(ThemeSlots, attributes(slots))]
pub fn derive_theme_slots(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    theme_slots::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[derive(Soa)]`, palantir's own, on a struct of `Copy` fields, named and with no generics:
/// `#[soa(Name)]` names its columns type, one buffer a field under one row count and one capacity,
/// with `Vec`'s row methods, a slice accessor a column, and `cols_mut`, every column borrowed
/// mutably at once as a `NameMut`, the one way to write rows in place. A pass that reads one column
/// streams it alone; a push checks one capacity and stores one length, and every column's slice is
/// as long, so indexing two columns at one row checks its bound once.
///
/// Hidden: palantir's crate-private row types are its only callers. Refused: `soa-rs`, a git pin
/// that blocks publishing; a `Vec` a column, each with its own length, whose push checks every
/// column's capacity and whose slices the optimizer cannot tell are as long.
#[proc_macro_derive(Soa, attributes(soa))]
pub fn derive_soa(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    soa::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// `#[derive(EffectParams)]` on a `#[repr(C)]` struct with named fields and no generics: each
/// field's name, byte offset and WGSL type, which `palantir::Assets::load_effect` checks against the
/// effect's parameter struct, member for member. Each field's type must be a
/// `palantir::ParamValue`. The struct also derives `bytemuck::Pod`, which the trait requires.
#[proc_macro_derive(EffectParams)]
pub fn derive_effect_params(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    effect_params::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
