//! Extempore Futurum Proc-Macros.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, parse_macro_input};

macro_rules! req_field {
    (named $data:ident, $field:literal) => {
        $data.named.iter().find(|f| {
            f.ident.as_ref().map_or(false, |i| i == $field)
        })  .map(|f| f.ident.as_ref().unwrap())
            .expect(&format!("No '{}' field found in #name", $field))
    };

    (data $data:ident, $field:literal) => {
        $data.fields.iter().find(|f| {
            f.ident.as_ref().map_or(false, |i| i == $field)
        })  .map(|f| f.ident.as_ref().unwrap())
            .expect(&format!("No '{}' field found in #name", $field))
    };
}

macro_rules! maybe_field {
    (named $data:ident, $field:literal) => {
        $data.named.iter().find(|f| {
            f.ident.as_ref().map_or(false, |i| i == $field)
        })  .map(|f| f.ident.as_ref().unwrap())
    };

    (data $data:ident, $field:literal) => {
        $data.fields.iter().find(|f| {
            f.ident.as_ref().map_or(false, |i| i == $field)
        })  .map(|f| f.ident.as_ref().unwrap())
    };
}

fn get_struct_fields(input: &DeriveInput) -> &syn::FieldsNamed {
    match &input.data {
        Data::Struct(data) => match &data.fields {
            syn::Fields::Named(fields) => fields,
            _ => unimplemented!("Only named fields supported.")
        },

        _ => unimplemented!("Only structs supported.")
    }
}

///
/// Derive [Xperienced] trait.
/// 
#[proc_macro_derive(Xperienced)]
pub fn derive_xperienced(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let fields = get_struct_fields(&input);
    let xp = req_field!(named fields, "xp");
    TokenStream::from(quote! { 
        impl crate::xp::Xperienced for #name {
            fn xp(&self) -> crate::xp::XP { self.#xp }
        }
    })
}

///
/// Derive [PartialXperienced] trait.
/// 
#[proc_macro_derive(PartialXperienced)]
pub fn derive_partialxperienced(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let fields = get_struct_fields(&input);
    let _ = req_field!(named fields, "xp");
    let next_xp = req_field!(named fields, "next_xp");
    TokenStream::from(quote! {
        impl crate::xp::PartialXperienced for #name {
            fn xp_next_rank(&self) -> crate::xp::XP { self.#next_xp }
        }
    })
}

///
/// Derive [XperiencedMut] trait.
/// 
#[proc_macro_derive(XperiencedMut)]
pub fn derive_xperienced_mut(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let fields = get_struct_fields(&input);
    let xp = req_field!(named fields, "xp");
    let next_xp = req_field!(named fields, "next_xp");
    let rank = req_field!(named fields, "rank");
    TokenStream::from(quote! {
        impl crate::xp::XperiencedMut for #name {
            fn add_xp(&mut self, amount: crate::xp::XP) -> (crate::rank::Rank, crate::rank::Rank) {
                let mut advances = 0;
                self.#xp += amount;
                
                while self.#xp > self.#next_xp {
                    advances += 1;
                    self.#rank += 1;
                    self.#xp -= self.#next_xp;
                    self.#next_xp = self.#next_xp * 110 / 100;
                }

                (self.#rank, advances)
            }
        }
    })
}

///
/// Derive [Graded] trait.
/// 
#[proc_macro_derive(Graded)]
pub fn derive_graded(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let fields = get_struct_fields(&input);
    let grade = req_field!(named fields, "grade");
    TokenStream::from(quote! {
        impl crate::grade::Graded for #name {
            fn grade(&self) -> &crate::grade::Grade {
                &self.#grade
            }
        }
    })
}

///
/// Derive [Named] trait.
/// 
#[proc_macro_derive(Named)]
pub fn derive_named(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let fields = get_struct_fields(&input);
    let name_f = req_field!(named fields, "name");
    TokenStream::from(quote! {
        impl crate::designation::Named for #name {
            fn name(&self) -> &str {
                &self.#name_f
            }

            fn set_name(&mut self, name: &str) -> &mut Self {
                self.#name_f = name.into();
                self
            }
        }
    })
}

///
/// Derive [Registered] trait.
/// 
#[proc_macro_derive(Registered)]
pub fn derive_registered(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let fields = get_struct_fields(&input);
    let id = req_field!(named fields, "id");
    TokenStream::from(quote! {
        impl crate::designation::Registered for #name {
            fn id<'a>(&'a self) -> &'a str {
                &self.#id
            }

            fn set_id(&mut self, id: &str) -> &mut Self {
                self.#id = id.into();
                self
            }
        }
    })
}
