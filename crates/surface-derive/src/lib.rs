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
      let mut chars = p.chars();
      match chars.next() {
        Some(c) => {
          let mut out = String::with_capacity(p.len());
          out.push(c.to_ascii_lowercase());
          out.push_str(chars.as_str());
          out
        }
        None => p,
      }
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
  skip_if: Option<syn::ExprPath>,
}
impl Named {
  fn read(attrs: &[Attribute]) -> syn::Result<Named> {
    let mut out = Named { name: None, all: None, skip: false, skip_if: None };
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
        if meta.path.is_ident("rename")
          && let Some(v) = said
        {
          out.name = Some(v.value());
        } else if meta.path.is_ident("rename_all")
          && let Some(v) = said
        {
          out.all = Some(v);
        } else if meta.path.is_ident("skip") || meta.path.is_ident("skip_serializing") {
          out.skip = true;
        } else if meta.path.is_ident("skip_serializing_if")
          && let Some(v) = said
        {
          out.skip_if = Some(v.parse()?);
        }
        Ok(())
      })?
    }
    Ok(out)
  }
  fn of(&self, ident: &Ident, all: Option<&LitStr>, variant: bool) -> syn::Result<String> {
    let raw = ident.unraw().to_string();
    if let Some(n) = &self.name {
      return Ok(n.clone());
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
  let mut data_generics = d.generics.clone();
  for param in data_generics.type_params_mut() {
    param.bounds.push(parse_quote!(::surface::view::Data));
  }
  let (_, ty_generics, _) = d.generics.split_for_impl();
  let (body, data_body) = match &d.data {
    Data::Struct(s) => {
      let Fields::Named(f) = &s.fields else {
        return Err(Error::new_spanned(&s.fields, "Model needs named fields"));
      };
      if !d.generics.params.is_empty() {
        generics.make_where_clause().predicates.push(parse_quote!(Self: Default + ::serde::Serialize));
      }
      let mut fields = vec![];
      let mut data_fields = vec![];
      for f in &f.named {
        let attrs = Named::read(&f.attrs)?;
        if attrs.skip {
          continue;
        }
        let ident = f.ident.as_ref().unwrap();
        let id = attrs.of(ident, container.all.as_ref(), false)?;
        let ty = &f.ty;
        fields.push(quote! { (#id.to_string(), <#ty as ::surface::view::Model>::ty()) });
        data_fields.push((id, ident, attrs.skip_if));
      }
      data_fields.sort_by(|a, b| a.0.cmp(&b.0));
      let data_body = if data_fields.is_empty() {
        quote! {
          fn datum(&self) -> ::surface::view::Datum<'_> {
            ::surface::view::Datum::Map
          }
        }
      } else {
        let mut terms = Vec::new();
        let fixed = data_fields.iter().filter(|f| f.2.is_none()).count();
        if fixed > 0 {
          terms.push(quote! { #fixed });
        }
        for (_, ident, skip_if) in &data_fields {
          if let Some(pred) = skip_if {
            terms.push(quote! { usize::from(!#pred(&self.#ident)) });
          }
        }
        let len_body = quote! { #(#terms)+* };
        let field_arms = data_fields.iter().map(|(serialized, ident, skip_if)| match skip_if {
          Some(pred) => quote! { #serialized if !#pred(&self.#ident) => Some(&self.#ident), },
          None => quote! { #serialized => Some(&self.#ident), },
        });
        let each_stmts = data_fields.iter().map(|(serialized, ident, skip_if)| match skip_if {
          Some(pred) => quote! {
            if !#pred(&self.#ident) && !__surface_f(#serialized, &self.#ident) {
              return;
            }
          },
          None => quote! {
            if !__surface_f(#serialized, &self.#ident) {
              return;
            }
          },
        });
        quote! {
          fn datum(&self) -> ::surface::view::Datum<'_> {
            ::surface::view::Datum::Map
          }
          fn len(&self) -> usize {
            #len_body
          }
          fn field(&self, __surface_name: &str) -> Option<&dyn ::surface::view::Data> {
            match __surface_name {
              #(#field_arms)*
              _ => None,
            }
          }
          fn each_field(&self, __surface_f: &mut dyn FnMut(&str, &dyn ::surface::view::Data) -> bool) {
            #(#each_stmts)*
          }
        }
      };
      (
        quote! { ::surface::view::Ty::Struct(::surface::view::Shape {
            name: #label.into(), fields: vec![#(#fields),*],
            blank: ::surface::view::serde_json::to_value(<#name #ty_generics as Default>::default()).unwrap(),
        }) },
        data_body,
      )
    }
    Data::Enum(e) => {
      if e.variants.is_empty() {
        return Err(Error::new_spanned(e.enum_token, "Model enums need at least one variant"));
      }
      let mut vs = Vec::with_capacity(e.variants.len());
      let mut arms = Vec::with_capacity(e.variants.len());
      let mut any_skipped = false;
      for v in &e.variants {
        if !matches!(v.fields, Fields::Unit) {
          return Err(Error::new_spanned(v, "Model enums support unit variants only"));
        }
        let attrs = Named::read(&v.attrs)?;
        if attrs.skip {
          any_skipped = true;
        } else {
          let serialized = attrs.of(&v.ident, container.all.as_ref(), true)?;
          let ident = &v.ident;
          arms.push(quote! { Self::#ident => ::surface::view::Datum::Str(#serialized), });
          vs.push(serialized);
        }
      }
      if vs.is_empty() {
        return Err(Error::new_spanned(e.enum_token, "Model enums need at least one serialized variant"));
      }
      if any_skipped {
        arms.push(quote! { _ => ::surface::view::Datum::Null, });
      }
      (
        quote! { ::surface::view::Ty::Enum(#label.into(), vec![#(#vs.to_string()),*]) },
        quote! {
          fn datum(&self) -> ::surface::view::Datum<'_> {
            match self {
              #(#arms)*
            }
          }
        },
      )
    }
    Data::Union(u) => {
      return Err(Error::new_spanned(u.union_token, "Model is for structs and enums"));
    }
  };
  let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
  let (data_impl_generics, data_ty_generics, data_where_clause) = data_generics.split_for_impl();
  Ok(
    quote! {
      impl #impl_generics ::surface::view::Model for #name #ty_generics #where_clause {
        fn ty() -> ::surface::view::Ty { #body }
      }
      impl #data_impl_generics ::surface::view::Data for #name #data_ty_generics #data_where_clause {
        #data_body
      }
    }
    .into(),
  )
}

#[cfg(test)]
mod tests {
  use super::cased;

  #[test]
  fn cased_handles_empty_and_non_ascii_camel_case() {
    assert_eq!(cased("__", "camelCase").as_deref(), Some(""));
    assert_eq!(cased("ä_name", "camelCase").as_deref(), Some("äName"));
  }
}
