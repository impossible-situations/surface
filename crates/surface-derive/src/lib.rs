use proc_macro::TokenStream;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Error, Fields, Ident, Lit, LitStr, Token, ext::IdentExt, parse_macro_input, parse_quote, token};

fn snake(variant: &str) -> String {
    let mut o = String::new();
    for (i, c) in variant.char_indices() {
        if c.is_uppercase() && i > 0 {
            o.push('_');
        }
        o.extend(c.to_lowercase());
    }
    o
}

fn cased(words: &str, rule: &str) -> Option<String> {
    let pascal = || {
        words
            .split('_')
            .map(|w| w.char_indices().map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c }).collect::<String>())
            .collect::<String>()
    };
    Some(match rule {
        "lowercase" | "snake_case" => words.into(),
        "UPPERCASE" | "SCREAMING_SNAKE_CASE" => words.to_uppercase(),
        "PascalCase" => pascal(),
        "camelCase" => {
            let p = pascal();
            p[..1].to_ascii_lowercase() + &p[1..]
        }
        "kebab-case" => words.replace('_', "-"),
        "SCREAMING-KEBAB-CASE" => words.to_uppercase().replace('_', "-"),
        _ => return None,
    })
}

struct Named {
    name: Option<String>,
    all: Option<LitStr>,
    skip: bool,
}
impl Named {
    fn read(attrs: &[Attribute]) -> syn::Result<Named> {
        let mut out = Named { name: None, all: None, skip: false };
        for attr in attrs.iter().filter(|a| a.path().is_ident("serde")) {
            attr.parse_nested_meta(|meta| {
                let mut said = None;
                if meta.input.peek(Token![=]) {
                    let v: Lit = meta.value()?.parse()?;
                    if let Lit::Str(v) = v {
                        said = Some(v)
                    }
                } else if meta.input.peek(token::Paren) {
                    meta.parse_nested_meta(|way| {
                        let v = way.value()?.parse()?;
                        if way.path.is_ident("serialize") {
                            said = Some(v)
                        }
                        Ok(())
                    })?
                }
                if meta.path.is_ident("rename") {
                    out.name = said.map(|v| v.value());
                } else if meta.path.is_ident("rename_all") {
                    out.all = said;
                } else if meta.path.is_ident("skip") || meta.path.is_ident("skip_serializing") {
                    out.skip = true;
                }
                Ok(())
            })?
        }
        Ok(out)
    }
    fn of(self, ident: &Ident, all: Option<&LitStr>, variant: bool) -> syn::Result<String> {
        let raw = ident.unraw().to_string();
        if let Some(n) = self.name {
            return Ok(n);
        }
        let Some(all) = all else { return Ok(raw) };
        let rule = all.value();
        let made = match rule.as_str() {
            "lowercase" | "UPPERCASE" if variant => cased(&raw.to_lowercase(), &rule),
            "PascalCase" if variant => Some(raw),
            _ => cased(&if variant { snake(&raw) } else { raw }, &rule),
        };
        made.ok_or_else(|| Error::new_spanned(all, "Model does not know this case"))
    }
}

#[proc_macro_derive(Model)]
pub fn model(input: TokenStream) -> TokenStream {
    let d = parse_macro_input!(input as DeriveInput);
    made(d).unwrap_or_else(|e| e.to_compile_error().into())
}

fn made(d: DeriveInput) -> syn::Result<TokenStream> {
    let name = &d.ident;
    let label = name.to_string();
    let container = Named::read(&d.attrs)?;
    let mut generics = d.generics.clone();
    for param in generics.type_params_mut() {
        param.bounds.push(parse_quote!(::surface::view::Model));
    }
    let (_, ty_generics, _) = d.generics.split_for_impl();
    let body = match &d.data {
        Data::Struct(s) => {
            let Fields::Named(f) = &s.fields else {
                return Err(Error::new_spanned(&s.fields, "Model needs named fields"));
            };
            if !d.generics.params.is_empty() {
                generics.make_where_clause().predicates.push(parse_quote!(Self: Default + ::serde::Serialize));
            }
            let mut fields = vec![];
            for f in &f.named {
                let attrs = Named::read(&f.attrs)?;
                if attrs.skip {
                    continue;
                }
                let id = attrs.of(f.ident.as_ref().unwrap(), container.all.as_ref(), false)?;
                let ty = &f.ty;
                fields.push(quote! { (#id.to_string(), <#ty as ::surface::view::Model>::ty()) });
            }
            quote! { ::surface::view::Ty::Struct(::surface::view::Shape {
                name: #label.into(), fields: vec![#(#fields),*],
                blank: ::surface::view::serde_json::to_value(<#name #ty_generics as Default>::default()).unwrap(),
            }) }
        }
        Data::Enum(e) => {
            if e.variants.is_empty() {
                return Err(Error::new_spanned(e.enum_token, "Model enums need at least one variant"));
            }
            let mut vs = Vec::with_capacity(e.variants.len());
            for v in &e.variants {
                if !matches!(v.fields, Fields::Unit) {
                    return Err(Error::new_spanned(v, "Model enums support unit variants only"));
                }
                let attrs = Named::read(&v.attrs)?;
                if !attrs.skip {
                    vs.push(attrs.of(&v.ident, container.all.as_ref(), true)?)
                }
            }
            if vs.is_empty() {
                return Err(Error::new_spanned(e.enum_token, "Model enums need at least one serialized variant"));
            }
            quote! { ::surface::view::Ty::Enum(#label.into(), vec![#(#vs.to_string()),*]) }
        }
        Data::Union(u) => {
            return Err(Error::new_spanned(u.union_token, "Model is for structs and enums"));
        }
    };
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    Ok(quote! { impl #impl_generics ::surface::view::Model for #name #ty_generics #where_clause { fn ty() -> ::surface::view::Ty { #body } } }
    .into())
}
