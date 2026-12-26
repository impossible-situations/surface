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

#[cfg(feature = "tools")]
mod parity {
  use serde::Serialize;
  use serde_json::{Value, json};
  use std::collections::HashMap;
  use surface::{
    Model, choice,
    view::{Data, Datum, Files, Later, Moment, Money, View, Wrong, ir::Plan, kept, names, plan::Set, reader::Reader, render},
  };

  choice! {
    enum Status {
      #[default]
      OnLoan,
      ReadyNow,
    }
  }

  names! {
    enum Glyph {
      Star = "star-fill",
      Check = "check-circle",
    }
  }

  #[derive(Model, Serialize, Default)]
  #[serde(rename_all = "snake_case")]
  enum Filter {
    #[default]
    AllItems,
    #[serde(skip)]
    Hidden,
  }

  #[derive(Model, Serialize, Default)]
  #[serde(rename_all = "camelCase")]
  struct Row {
    id: String,
    display_name: String,
    #[serde(rename = "price")]
    unit_cost: Money,
    status: Status,
    glyph: Glyph,
    #[serde(skip_serializing_if = "String::is_empty")]
    note: String,
    #[allow(dead_code)]
    #[serde(skip)]
    internal: u32,
    #[allow(dead_code)]
    #[serde(skip_serializing)]
    secret: String,
    r#type: bool,
  }

  #[derive(Model, Serialize, Default)]
  #[serde(rename_all = "camelCase")]
  struct Empty {}

  #[derive(Model, Serialize, Default)]
  struct Boxed<T> {
    item: T,
    tag: String,
  }

  struct RawText(&'static str);
  impl Data for RawText {
    fn datum(&self) -> Datum<'_> {
      Datum::Str(self.0)
    }
  }

  #[derive(Model, Serialize, Default)]
  #[serde(rename_all = "camelCase")]
  struct Complex {
    title: String,
    #[serde(rename = "maxCount")]
    big_num: u64,
    at: Moment,
    total: Money,
    limit: Money,
    server_cost: Money,
    status: Status,
    glyph: Glyph,
    filter: Filter,
    body: View,
    wrong: Wrong,
    rows: Vec<Row>,
    tags: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    subtitle: String,
    #[allow(dead_code)]
    #[serde(skip)]
    scratch: String,
    r#type: bool,
    empty: Empty,
    boxed: Boxed<String>,
    deferred: Later<String>,
    deferred_row: Later<Row>,
  }

  fn plan_for<T: surface::view::Model>(src: &str, modules: &[&str]) -> Plan {
    let files = Files::given([("page.view.html".to_string(), src.to_string())]);
    let mods: Vec<String> = modules.iter().map(|m| (*m).to_string()).collect();
    let set = Set::read(&files, &mods).unwrap_or_else(|f| panic!("{}", f.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")));
    set.plan("page", &T::ty()).unwrap_or_else(|f| panic!("{}", f.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")))
  }

  fn reader() -> Reader {
    Reader::new("en-AU", "Australia/Sydney", Some("Australia/Perth"), Moment(1_798_074_000))
  }

  fn sample(subtitle: &str, deferred: Later<String>, deferred_row: Later<Row>) -> Complex {
    let mut wrong = Wrong::default();
    wrong.add("title", "needs a word");
    Complex {
      title: "A <script> & \"quote\"".into(),
      big_num: u64::MAX,
      at: Moment(1_798_070_400),
      total: Money::new(2599, "AUD"),
      limit: Money::new(1000, "AUD"),
      server_cost: Money::new(2599, "AUD"),
      status: Status::ReadyNow,
      glyph: Glyph::Check,
      filter: Filter::AllItems,
      body: View::kept("<em>drawn</em>"),
      wrong,
      rows: vec![
        Row {
          id: "r1".into(),
          display_name: "First <row>".into(),
          unit_cost: Money::new(1250, "AUD"),
          status: Status::OnLoan,
          glyph: Glyph::Star,
          note: String::new(),
          internal: 7,
          secret: "hide".into(),
          r#type: true,
        },
        Row {
          id: "r2".into(),
          display_name: "Second".into(),
          unit_cost: Money::new(1349, "AUD"),
          status: Status::ReadyNow,
          glyph: Glyph::Check,
          note: "kept".into(),
          internal: 9,
          secret: "hide2".into(),
          r#type: false,
        },
      ],
      tags: vec!["alpha".into(), "beta".into()],
      subtitle: subtitle.into(),
      scratch: "ignored".into(),
      r#type: true,
      empty: Empty {},
      boxed: Boxed { item: "wrapped".into(), tag: "t1".into() },
      deferred,
      deferred_row,
    }
  }

  const VIEW: &str = concat!(
    "<section live=\"title, maxCount, total, limit, status, glyph, filter, rows, tags, subtitle, type, empty, boxed, deferred\">",
    "<h1>{title}</h1>",
    "<p data-max=\"{maxCount}\" data-type=\"{type}\">{maxCount}</p>",
    "<p>{at.usual()} / {at.ago()}</p>",
    "<p if=\"total.above(limit)\">over</p>",
    "<p>{serverCost}</p>",
    "<p>{status} {glyph} {filter}</p>",
    "<div>{body}</div>",
    "<p if=\"!wrong.is_empty()\">{wrong.at('title')}</p>",
    "<p if=\"subtitle != ''\">{subtitle}</p>",
    "<p>{boxed.item} ({boxed.tag})</p>",
    "<p>{deferred}</p>",
    "<p>{deferredRow.displayName}</p>",
    "<p if=\"tags.contains('beta')\">{rows.len()}</p>",
    "<ul><li each=\"row in rows\" id=\"{row.id}\" data-flag=\"{row.type}\" data-note=\"{row.note}\">",
    "<span>{row.displayName}: ({row.status}, {row.glyph})</span><span if=\"row.price.above(limit)\">high</span>",
    "</li></ul>",
    "</section>",
  );

  fn canonical(v: Value) -> Value {
    match v {
      Value::Array(l) => Value::Array(l.into_iter().map(canonical).collect()),
      Value::Object(m) => {
        let mut entries: Vec<_> = m.into_iter().map(|(k, v)| (k, canonical(v))).collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        Value::Object(entries.into_iter().collect())
      }
      other => other,
    }
  }

  fn script_json(html: &str) -> Value {
    let start = html.find("<script type=\"application/json\">").unwrap() + "<script type=\"application/json\">".len();
    let end = start + html[start..].find("</script>").unwrap();
    serde_json::from_str(&html[start..end]).unwrap()
  }

  #[test]
  fn direct_data_render_matches_serde_json_value_byte_for_byte() {
    let plan = plan_for::<Complex>(VIEW, &["live"]);
    let r = reader();
    for subtitle in ["", "present"] {
      let model = sample(subtitle, Later::Now("ready".into()), Later::Now(Row { display_name: "now-row".into(), ..Row::default() }));
      let raw = serde_json::to_value(&model).unwrap();
      let value = canonical(raw.clone());
      let direct = render::render(&plan, &model, &r);
      let via_json = render::render(&plan, &value, &r);
      assert_eq!(direct, via_json);
      assert_eq!(script_json(&direct), script_json(&render::render(&plan, &raw, &r)));
      assert!(direct.contains(&u64::MAX.to_string()));
      assert!(direct.contains("<em>drawn</em>"));
      assert!(direct.contains("needs a word"));
      assert!(direct.contains("<script type=\"application/json\">"));
      assert!(!direct.contains("hide"));
      assert!(!direct.contains("ignored"));
    }
  }

  #[test]
  fn kept_and_finish_match_serde_json_value_byte_for_byte() {
    let plan = plan_for::<Complex>(VIEW, &["live"]);
    let nobody = Reader::new("en-AU", "UTC", None, Moment(0));
    let r = reader();
    let model = sample("sub", Later::Named("greeting".into()), Later::Named("row".into()));
    let value = canonical(serde_json::to_value(&model).unwrap());

    let kept_direct = kept::keep(&plan, &model, &nobody, u64::MAX).unwrap();
    let kept_json = kept::keep(&plan, &value, &nobody, u64::MAX).unwrap();
    assert_eq!(serde_json::to_string(&kept_direct).unwrap(), serde_json::to_string(&kept_json).unwrap());

    let known: HashMap<&str, Value> = HashMap::from([("greeting", json!("hello <world>")), ("row", json!({"displayName": "late-row"}))]);
    let out_direct = kept_direct.finish(&known, &r, u64::MAX).unwrap();
    let out_json = kept_json.finish(&known, &r, u64::MAX).unwrap();
    assert_eq!(out_direct, out_json);
    assert!(out_direct.contains("hello &lt;world&gt;"));
    assert!(out_direct.contains("late-row"));
  }

  #[test]
  fn empty_struct_skipped_variant_and_generic_data_without_default_or_serialize() {
    let empty_plan = plan_for::<Empty>("<p>ok</p>", &[]);
    let r = reader();
    let empty = Empty {};
    assert_eq!(render::render(&empty_plan, &empty, &r), render::render(&empty_plan, &serde_json::to_value(&empty).unwrap(), &r));
    assert!(matches!(Filter::Hidden.datum(), Datum::Null));

    let boxed_plan = plan_for::<Boxed<String>>("<p>{item}:{tag}</p>", &[]);
    let raw = Boxed { item: RawText("plain"), tag: "ok".into() };
    assert_eq!(render::render(&boxed_plan, &raw, &r), "<p>plain:ok</p>");
  }
}
