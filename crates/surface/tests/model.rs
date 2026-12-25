use serde::Serialize;
use surface::{
  Model,
  view::{Model as _, Ty},
};

#[derive(Model, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct Camel {
  first_name: String,
  #[serde(skip_serializing_if = "String::is_empty", rename = "surname")]
  last_name: String,
  #[serde(rename(serialize = "born", deserialize = "birth"))]
  year: i64,
  r#type: bool,
}
#[derive(Model, Serialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Pascal {
  first_name: String,
}
#[derive(Model, Serialize, Default)]
#[serde(rename_all = "SCREAMING-KEBAB-CASE")]
struct Loud {
  first_name: String,
}
#[derive(Model, Serialize, Default)]
#[serde(rename_all = "lowercase")]
#[allow(non_snake_case)]
struct LowerFields {
  MixedCase: String,
  first_Name: String,
}
#[derive(Model, Serialize, Default)]
#[serde(rename_all(serialize = "camelCase"), rename_all(deserialize = "snake_case"))]
struct SplitRename {
  first_name: String,
  #[serde(rename(serialize = "given"), rename(deserialize = "first"))]
  last_name: String,
  #[serde(rename = "born", rename(deserialize = "birth"))]
  year: i64,
}
#[derive(Model, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct LeadingUnderscore {
  _first_name: String,
}

macro_rules! kinds {
    ($($name:ident $case:literal),*) => {$(
        #[derive(Model, Serialize, Default)]
        #[serde(rename_all = $case)]
        enum $name { #[default] OnLoan, InStock2 }
    )*};
}
kinds!(Lower "lowercase", Upper "UPPERCASE", PascalKind "PascalCase", CamelKind "camelCase", Snake "snake_case", Shout "SCREAMING_SNAKE_CASE", Kebab "kebab-case", LoudKebab "SCREAMING-KEBAB-CASE");

fn fields<T: surface::view::Model + Serialize>(given: T) {
  let Ty::Struct(s) = T::ty() else { panic!() };
  let mut said: Vec<_> = s.fields.iter().map(|f| f.0.clone()).collect();
  said.sort();
  let sent = serde_json::to_value(given).unwrap();
  let mut sent: Vec<_> = sent.as_object().unwrap().keys().cloned().collect();
  sent.sort();
  assert_eq!(said, sent);
}

#[test]
fn a_model_names_its_fields_as_they_are_sent() {
  fields(Camel { last_name: "Tully".into(), ..Default::default() });
  fields(Pascal::default());
  fields(Loud::default());
  fields(LowerFields::default());
  fields(SplitRename::default());
  fields(LeadingUnderscore::default());
}
#[test]
fn a_model_names_its_choices_as_they_are_sent() {
  macro_rules! same {
        ($($name:ident),*) => {$(
            let Ty::Enum(_, said) = $name::ty() else { panic!() };
            let sent = [$name::OnLoan, $name::InStock2].map(|k| serde_json::to_value(k).unwrap().as_str().unwrap().to_string());
            assert_eq!(said, sent);
        )*};
    }
  same!(Lower, Upper, PascalKind, CamelKind, Snake, Shout, Kebab, LoudKebab);
}
