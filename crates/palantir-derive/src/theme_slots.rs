//! `#[derive(ThemeSlots)]`'s expansion.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, Field};

use crate::options::{Errors, named_fields};

pub(crate) fn expand(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let mut errors = Errors::default();
    for attr in &input.attrs {
        if attr.path().is_ident("slots") {
            errors.push(syn::Error::new_spanned(
                attr,
                "#[slots(...)] goes on a field",
            ));
        }
    }
    let mut fields = Vec::new();
    for field in named_fields(input, "ThemeSlots")? {
        if errors.keep(is_skipped(field)) == Some(false) {
            fields.push(field.ident.as_ref().expect("named fields have idents"));
        }
    }
    let fields = errors.or(fields)?;
    Ok(quote! {
        impl #impl_generics ::palantir::widget::ThemeSlots for #name #ty_generics #where_clause {
            fn each_slot(
                &self,
                visit: &mut dyn ::core::ops::FnMut(::palantir::widget::ThemeSlot<'_>),
            ) {
                #(
                    ::palantir::widget::ThemeSlots::each_slot(&self.#fields, visit);
                )*
            }

            fn each_text_mut(
                &mut self,
                visit: &mut dyn ::core::ops::FnMut(::palantir::widget::ThemeText<'_>),
            ) {
                #(
                    ::palantir::widget::ThemeSlots::each_text_mut(&mut self.#fields, visit);
                )*
            }
        }
    })
}

/// Whether `field` is marked `#[slots(skip)]`.
fn is_skipped(field: &Field) -> syn::Result<bool> {
    let mut skipped = false;
    for attr in &field.attrs {
        if !attr.path().is_ident("slots") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("skip") {
                return Err(meta.error("unknown #[slots(...)] option; expected `skip`"));
            }
            if skipped {
                return Err(meta.error("`skip` given twice"));
            }
            skipped = true;
            Ok(())
        })?;
    }
    Ok(skipped)
}

#[cfg(test)]
mod tests {
    use crate::theme_slots;
    use syn::{DeriveInput, parse_quote};

    /// The walk visits every field in field order but those marked `#[slots(skip)]`, and refuses
    /// what is not a struct with named fields.
    #[test]
    fn the_visits_take_every_field_in_order() {
        let walked = theme_slots::expand(&parse_quote! {
            struct S { a: f32, #[animate(snap)] b: u8, #[slots(skip)] left_out: String, c: u16 }
        })
        .expect("a text walk")
        .to_string();
        assert!(walked.contains("ThemeSlots for S"), "{walked}");
        let visits: Vec<usize> = ["self . a", "self . b", "self . c"]
            .iter()
            .map(|field| walked.find(field).expect(field))
            .collect();
        assert!(visits.is_sorted(), "{walked}");
        assert!(!walked.contains("left_out"), "{walked}");
        for walk in ["each_slot (", "each_text_mut ("] {
            assert_eq!(
                walked.matches(walk).count(),
                4,
                "{walk}: itself and a call a field"
            );
        }

        let error = theme_slots::expand(&parse_quote! { struct T(f32); }).expect_err("tuple");
        assert_eq!(
            error.to_string(),
            "ThemeSlots can only be derived on structs with named fields"
        );
    }

    /// An option that does nothing would leave a field unchecked or visited against its author's
    /// word, so each is refused.
    #[test]
    fn a_wrong_option_is_refused() {
        let cases: [(DeriveInput, &str); 4] = [
            (
                parse_quote! { struct S { #[slots(none)] a: f32 } },
                "unknown #[slots(...)] option; expected `skip`",
            ),
            (
                parse_quote! { struct S { #[slots(skip, skip)] a: f32 } },
                "`skip` given twice",
            ),
            (
                parse_quote! { struct S { #[slots(skip)] #[slots(skip)] a: f32 } },
                "`skip` given twice",
            ),
            (
                parse_quote! { #[slots(skip)] struct S { a: f32 } },
                "#[slots(...)] goes on a field",
            ),
        ];
        for (input, message) in cases {
            let error = theme_slots::expand(&input).expect_err(message);
            assert_eq!(error.to_string(), message);
        }
    }
}
