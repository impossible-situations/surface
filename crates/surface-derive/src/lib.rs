use proc_macro::TokenStream;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Error, Fields, LitStr, parse_macro_input, parse_quote};

fn rename_case(s: &str, rule: &str) -> String {
    match rule {
        "lowercase" => s.to_lowercase(),
        "UPPERCASE" => s.to_uppercase(),
        "snake_case" => {
            let mut o = String::new();
            for (i, c) in s.chars().enumerate() {
                if c.is_uppercase() && i > 0 {
                    o.push('_');
                }
                o.extend(c.to_lowercase());
            }
            o
        }
        "SCREAMING_SNAKE_CASE" => rename_case(s, "snake_case").to_uppercase(),
        "kebab-case" => rename_case(s, "snake_case").replace('_', "-"),
        "SCREAMING-KEBAB-CASE" => rename_case(s, "kebab-case").to_uppercase(),
        "camelCase" => {
            let mut chars = s.chars();
            match chars.next() {
                Some(first) => first.to_lowercase().chain(chars).collect(),
                None => String::new(),
            }
        }
        _ => s.to_string(),
    }
}

struct SerdeAttrs {
    rename: Option<String>,
    rename_all: Option<String>,
    skip: bool,
}

fn serde_attrs(attrs: &[Attribute]) -> SerdeAttrs {
    let mut out = SerdeAttrs { rename: None, rename_all: None, skip: false };
    for attr in attrs {
        if !attr.path().is_ident("serde") {
            continue;
        }
        let _ = attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("rename") {
                if let Ok(v) = meta.value()
                    && let Ok(lit) = v.parse::<LitStr>()
                {
                    out.rename = Some(lit.value());
                }
            } else if meta.path.is_ident("rename_all") {
                if let Ok(v) = meta.value()
                    && let Ok(lit) = v.parse::<LitStr>()
                {
                    out.rename_all = Some(lit.value());
                }
            } else if meta.path.is_ident("skip") || meta.path.is_ident("skip_serializing") {
                out.skip = true;
            }
            Ok(())
        });
    }
    out
}

#[proc_macro_derive(Model)]
pub fn model(input: TokenStream) -> TokenStream {
    let d = parse_macro_input!(input as DeriveInput);
    let name = &d.ident;
    let label = name.to_string();
    let container = serde_attrs(&d.attrs);
    let mut generics = d.generics.clone();
    for param in generics.type_params_mut() {
        param.bounds.push(parse_quote!(::surface::view::Model));
    }
    let (_, ty_generics, _) = d.generics.split_for_impl();
    let body = match &d.data {
        Data::Struct(s) => {
            let Fields::Named(f) = &s.fields else {
                return Error::new_spanned(&s.fields, "Model needs named fields").to_compile_error().into();
            };
            if !d.generics.params.is_empty() {
                generics.make_where_clause().predicates.push(parse_quote!(Self: Default + ::serde::Serialize));
            }
            let fields = f.named.iter().filter_map(|f| {
                let attrs = serde_attrs(&f.attrs);
                if attrs.skip {
                    return None;
                }
                let raw = f.ident.as_ref().unwrap().to_string();
                let clean = raw.strip_prefix("r#").unwrap_or(&raw);
                let id = attrs
                    .rename
                    .or_else(|| container.rename_all.as_deref().map(|r| rename_case(clean, r)))
                    .unwrap_or_else(|| clean.to_string());
                let ty = &f.ty;
                Some(quote! { (#id.to_string(), <#ty as ::surface::view::Model>::ty()) })
            });
            quote! { ::surface::view::Ty::Struct(::surface::view::Shape {
                name: #label.into(), fields: vec![#(#fields),*],
                blank: ::surface::view::serde_json::to_value(<#name #ty_generics as Default>::default()).unwrap(),
            }) }
        }
        Data::Enum(e) => {
            if e.variants.is_empty() {
                return Error::new_spanned(e.enum_token, "Model enums need at least one variant").to_compile_error().into();
            }
            let mut vs = Vec::with_capacity(e.variants.len());
            for v in &e.variants {
                if !matches!(v.fields, Fields::Unit) {
                    return Error::new_spanned(v, "Model enums support unit variants only").to_compile_error().into();
                }
                let attrs = serde_attrs(&v.attrs);
                if attrs.skip {
                    continue;
                }
                let raw = v.ident.to_string();
                let clean = raw.strip_prefix("r#").unwrap_or(&raw);
                let renamed = attrs
                    .rename
                    .or_else(|| container.rename_all.as_deref().map(|r| rename_case(clean, r)))
                    .unwrap_or_else(|| clean.to_string());
                vs.push(renamed);
            }
            if vs.is_empty() {
                return Error::new_spanned(e.enum_token, "Model enums need at least one serialized variant").to_compile_error().into();
            }
            quote! { ::surface::view::Ty::Enum(#label.into(), vec![#(#vs.to_string()),*]) }
        }
        Data::Union(u) => {
            return Error::new_spanned(u.union_token, "Model is for structs and enums").to_compile_error().into();
        }
    };
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    quote! { impl #impl_generics ::surface::view::Model for #name #ty_generics #where_clause { fn ty() -> ::surface::view::Ty { #body } } }
        .into()
}
