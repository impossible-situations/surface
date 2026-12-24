use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, parse_macro_input};

fn snake(s: &str) -> String {
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            o.push('_');
        }
        o.extend(c.to_lowercase());
    }
    o
}

#[proc_macro_derive(Model)]
pub fn model(input: TokenStream) -> TokenStream {
    let d = parse_macro_input!(input as DeriveInput);
    let name = &d.ident;
    let label = name.to_string();
    let body = match &d.data {
        Data::Struct(s) => {
            let Fields::Named(f) = &s.fields else { panic!("Model needs named fields") };
            let fields = f.named.iter().map(|f| {
                let id = f.ident.as_ref().unwrap().to_string();
                let ty = &f.ty;
                quote! { (#id.to_string(), <#ty as ::surface::view::Model>::ty()) }
            });
            quote! { ::surface::view::Ty::Struct(::surface::view::Shape {
                name: #label.into(), fields: vec![#(#fields),*],
                blank: ::surface::view::serde_json::to_value(<#name as Default>::default()).unwrap(),
            }) }
        }
        Data::Enum(e) => {
            let vs = e.variants.iter().map(|v| snake(&v.ident.to_string()));
            quote! { ::surface::view::Ty::Enum(#label.into(), vec![#(#vs.to_string()),*]) }
        }
        _ => panic!("Model is for structs and enums"),
    };
    quote! { impl ::surface::view::Model for #name { fn ty() -> ::surface::view::Ty { #body } } }.into()
}
