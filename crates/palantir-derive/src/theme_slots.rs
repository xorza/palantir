//! `#[derive(ThemeSlots)]`'s expansion.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::DeriveInput;

use crate::options::named_fields;

pub(crate) fn expand(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let fields: Vec<_> = named_fields(input, "ThemeSlots")?
        .iter()
        .map(|f| f.ident.as_ref().expect("named fields have idents"))
        .collect();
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

#[cfg(test)]
mod tests {
    use crate::theme_slots;
    use syn::parse_quote;

    /// The walk visits every field in field order and refuses what is not a struct with named
    /// fields.
    #[test]
    fn the_visits_take_every_field_in_order() {
        let walked = theme_slots::expand(&parse_quote! {
            struct S { a: f32, #[animate(snap)] b: u8, c: u16 }
        })
        .expect("a text walk")
        .to_string();
        assert!(walked.contains("ThemeSlots for S"), "{walked}");
        let visits: Vec<usize> = ["self . a", "self . b", "self . c"]
            .iter()
            .map(|field| walked.find(field).expect(field))
            .collect();
        assert!(visits.is_sorted(), "{walked}");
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
}
