use serde_json::json;
use surface_view::{
  Files, Moment, Ty,
  ir::Plan,
  kept::{self, Kept, LATER},
  plan::{self, Set},
  reader::Reader,
  render::{self, Stopped},
};

const PARTS: &[(&str, &str)] = &[
  ("tokens.css", ":root { --space-1: 1px; --space-2: 2px; }"),
  ("icons.svg", "<svg><symbol id=\"x\"></symbol></svg>"),
  (
    "icon.view.html",
    "<part name=\"Icon\"><param name=\"name\"><svg aria-hidden=\"true\"><use href=\"/assets/icons.svg#{name}\"></use></svg></part>",
  ),
  (
    "chip.view.html",
    "<part name=\"Chip\"><param name=\"tone\" values=\"plain good warn bad\" default=\"plain\"><span data-tone=\"{tone}\"><children /></span></part>",
  ),
  (
    "button.view.html",
    "<part name=\"button\"><param name=\"kind\" values=\"plain danger bare\" default=\"plain\"><param name=\"type\" values=\"button submit reset\" default=\"button\"><button if=\"kind != 'bare'\" type=\"{type}\" data-kind=\"{kind}\"><children /></button><button if=\"kind == 'bare'\" type=\"{type}\"><children /></button></part>",
  ),
  (
    "input.view.html",
    "<part name=\"input\" reads=\"Field\"><param name=\"id\" default=\"{Field.id}\"><input id=\"{id}\" aria-describedby=\"{Field.about}\"></part>",
  ),
  (
    "field.view.html",
    "<part name=\"Field\"><param name=\"id\" auto><let name=\"about\" value=\"{parts.Hint ? id + '-hint' : ''}\"><div><children /></div></part><part name=\"Field.Label\" required once><label for=\"{Field.id}\"><children /></label></part><part name=\"Field.Hint\" once><small id=\"{Field.id}-hint\"><children /></small></part>",
  ),
  (
    "dialog.view.html",
    "<part name=\"Dialog\"><param name=\"id\" auto><children /></part><part name=\"Dialog.Trigger\"><button command=\"show-modal\" commandfor=\"{Dialog.id}\"><children /></button></part><part name=\"Dialog.Content\" required once><dialog id=\"{Dialog.id}\" aria-labelledby=\"{Dialog.id}-title\"><children /></dialog></part><part name=\"Dialog.Title\" required once><h2 id=\"{Dialog.id}-title\"><children /></h2></part>",
  ),
  (
    "item.view.html",
    "<part name=\"Item\"><a if=\"given.href\" class=\"root\"><children /></a><button if=\"!given.href\" kind=\"bare\" class=\"root\"><children /></button></part>",
  ),
  ("item.css", ".root { display: flex; }"),
  (
    "time.view.html",
    "<part name=\"time\"><param name=\"value\" takes=\"moment\"><param name=\"show\" values=\"ago usual\" default=\"usual\"><time datetime=\"{value}\">{show == 'ago' ? value.ago() : value.usual()}</time></part>",
  ),
];
fn files(all: &[(&str, &str)]) -> Files {
  Files::given(PARTS.iter().chain(all).map(|(n, t)| (n.to_string(), t.to_string())))
}
fn ty() -> Ty {
  Ty::read("Page", &json!({"name": "text", "n": "number", "at": "moment", "cost": "money", "tone": ["good", "odd"], "tags": ["text"], "rows": [{"id": "text", "name": "text"}], "href": "text"})).unwrap()
}
fn installed(src: &str, modules: &[&str]) -> Result<Plan, String> {
  let modules: Vec<String> = modules.iter().map(|m| m.to_string()).collect();
  let set =
    Set::read(&files(&[("page.view.html", src)]), &modules).map_err(|f| f.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\n"))?;
  set.plan("page", &ty()).map_err(|f| f.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\n"))
}
fn plan(src: &str) -> Result<Plan, String> {
  installed(src, &[])
}
fn html(src: &str) -> String {
  let model = json!({"name": "<b>&", "n": 1284, "at": 1_798_070_400, "cost": {"minor": 1050, "currency": "AUD"}, "tone": "odd", "tags": "good", "rows": [{"id": "a", "name": "A"}, {"id": "b", "name": "B"}], "href": "javascript:alert(1)"});
  let (plan, reader) =
    (plan(src).unwrap_or_else(|e| panic!("{e}")), Reader::new("en-AU", "Australia/Sydney", Some("Australia/Perth"), Moment(1_798_074_000)));
  let kept: Plan = serde_json::from_slice(&serde_json::to_vec(&plan).unwrap()).unwrap();
  let out = render::render(&plan, &model, &reader);
  assert_eq!(render::render(&kept, &model, &reader), out, "{src} draws differently once it is stored");
  assert_eq!(in_two(&plan, &model, &reader), out, "{src} draws differently when it is finished later");
  out
}
fn in_two(plan: &Plan, model: &serde_json::Value, reader: &Reader) -> String {
  let fields = model.as_object().unwrap();
  let named = fields.keys().map(|k| (k.clone(), json!({LATER: k}))).collect::<serde_json::Map<_, _>>().into();
  let nobody = Reader::new("en-AU", "UTC", None, Moment(0));
  let kept: Kept = serde_json::from_slice(&serde_json::to_vec(&kept::keep(plan, &named, &nobody, u64::MAX).unwrap()).unwrap()).unwrap();
  assert!(kept.names().iter().all(|n| fields.contains_key(*n)));
  kept.finish(&fields.iter().map(|(k, v)| (k.as_str(), v.clone())).collect(), reader, u64::MAX).unwrap()
}
#[track_caller]
fn refuses(src: &str, says: &str) {
  match plan(src) {
    Err(e) => assert!(e.contains(says), "{src}\n said {e}\n not  {says}"),
    Ok(_) => panic!("{src}\n was accepted"),
  }
}

const DIALOG: &str =
  "<Dialog><Dialog.Trigger>Open</Dialog.Trigger><Dialog.Content><Dialog.Title>T</Dialog.Title></Dialog.Content></Dialog>";

#[test]
fn a_mistake_in_composing_is_refused_with_what_to_do() {
  assert!(plan(DIALOG).is_ok());
  refuses("<Dialog><Dialog.Content><p>x</p></Dialog.Content></Dialog>", "Dialog.Title");
  refuses(
    &DIALOG.replace("<Dialog.Title>T</Dialog.Title>", "<Dialog.Title>T</Dialog.Title><Dialog.Title>U</Dialog.Title>"),
    "already has a <Dialog.Title>",
  );
  refuses("<Dialog.Title>T</Dialog.Title>", "<Dialog.Title> goes inside <Dialog>");
  refuses("<Chip ton=\"good\">x</Chip>", "did you mean `tone`?");
  refuses("<Chip tone=\"great\">x</Chip>", "it is one of plain, good, warn, bad");
  refuses("<Chip tone=\"{tone}\">x</Chip>", "this is `odd`");
  refuses("<Chipp>x</Chipp>", "did you mean `Chip`?");
  refuses("<Icon name=\"nope\" />", "icons.svg has no `nope`");
  refuses("<Icon name=\"{name}\" />", "view::names!");
  refuses("<Icon name=\"{tone}\" />", "icons.svg has no `good`");
  refuses("<Icon name=\"{n > 1 ? 'x' : 'y'}\" />", "icons.svg has no `y`");
  assert_eq!(plan("<Icon name=\"{n > 1 ? 'x' : 'x'}\" />").unwrap().symbols, [("icons.svg".to_string(), "x".to_string())].into());
  refuses("<Icon />", "name");
}
#[test]
fn a_mistake_in_markup_is_refused() {
  refuses("<p clas=\"x\">x</p>", "did you mean `class`?");
  refuses("<dvi>x</dvi>", "did you mean `div`?");
  refuses("<p>{nme}</p>", "name");
  refuses("<button><Icon name=\"x\" /></button>", "no name");
  refuses("<input name=\"q\">", "has no name");
  refuses("<label for=\"p\">Q</label><input id=\"q\" name=\"q\">", "has no name");
  assert!(plan("<label for=\"q\">Q</label><input id=\"q\" name=\"q\">").is_ok());
  refuses("<a href=\"javascript:go()\">x</a>", "could run a script");
  refuses("<p onclick=\"x()\">x</p>", "inline handler");
  refuses("<p style=\"color:red\">x</p>", "inline style");
  refuses("<form filter><button>x</button></form>", "needs the `filter` module");
  refuses("<script>x()</script>", "script");
  refuses("<iframe srcdoc=\"{name}\"></iframe>", "srcdoc");
  let file = |how: &str| format!("<form method=\"post\" action=\"/x\" {how}><input type=\"file\" name=\"f\" aria-label=\"F\"></form>");
  refuses(&file(""), "sends only its name");
  refuses(&file("enctype=\"multipart/form-data\""), "needs the `upload` module");
}
#[test]
fn what_would_end_a_paragraph_is_refused_inside_one() {
  refuses("<p>a <span><div>b</div></span></p>", "a browser ends the <p> where this <div> starts");
  refuses("<p>\n  <Dialog><Dialog.Content><Dialog.Title>T</Dialog.Title></Dialog.Content></Dialog>\n</p>", "page.view.html:2:");
  assert!(plan("<div><p>a <em>b</em></p><div>c</div></div>").is_ok());
}
#[test]
fn what_has_no_name_is_found_where_the_page_wrote_it() {
  refuses("<Dialog>\n  <p>x</p>\n  <input name=\"q\">\n</Dialog>", "page.view.html:3:3");
  refuses("<Dialog>\n  <Item><Icon name=\"x\" /></Item>\n</Dialog>", "page.view.html:2:3");
  refuses("<Dialog>\n  <Item><Icon name=\"x\" /></Item>\n</Dialog>", "It is at item.view.html:1:");
}
#[test]
fn parts_are_joined_without_a_script() {
  let h = html("<Field><Field.Label>L</Field.Label><input name=\"a\"><Field.Hint>H</Field.Hint></Field>");
  assert!(
    h.contains("for=\"page-1\"")
      && h.contains("id=\"page-1\"")
      && h.contains("aria-describedby=\"page-1-hint\"")
      && h.contains("id=\"page-1-hint\""),
    "{h}"
  );
  let h = html(
    "<Dialog><Dialog.Trigger kind=\"danger\">Open</Dialog.Trigger><Dialog.Content><Dialog.Title>T</Dialog.Title></Dialog.Content></Dialog>",
  );
  assert!(
    h.contains("data-kind=\"danger\"") && h.contains("commandfor=\"page-1\"") && h.contains("aria-labelledby=\"page-1-title\""),
    "{h}"
  );
  let h = html("<Item href=\"/a\">A</Item><Item>B</Item>");
  assert!(h.contains("<a class=\"item_root\" href=\"/a\"") && h.contains("<button type=\"button\" class=\"item_root\""), "{h}");
}
#[test]
fn each_row_gets_names_of_its_own() {
  let h = html("<Field each=\"r in rows\"><Field.Label>{r.name}</Field.Label><input name=\"{r.id}\"></Field>");
  assert!(h.contains("id=\"page-1-a\"") && h.contains("id=\"page-1-b\""), "{h}");
}
#[test]
fn values_are_written_for_who_reads_them() {
  assert_eq!(html("<p>{name}</p>"), "<p>&lt;b&gt;&amp;</p>");
  assert_eq!(html("<p>{n} {cost} {n.count('order', 'orders')}</p>"), "<p>1,284 $10.50 1,284 orders</p>");
  assert_eq!(html("<p data-n=\"{n}\">x</p>"), "<p data-n=\"1284\">x</p>");
  let h = html("<time value=\"{at}\" show=\"ago\" />");
  assert!(h.contains("datetime=\"2026-12-24T00:00:00Z\"") && h.contains(">1 hour ago<"), "{h}");
  assert_eq!(html("<a href=\"{href}\">x</a>").matches("javascript").count(), 0);
  assert!(html("<a href=\"/x/{name}\">x</a>").contains("/x/%3Cb%3E%26"));
  assert_eq!(surface_view::expr::encoded("café/a b"), "caf%C3%A9%2Fa%20b");
}
#[test]
fn markdown_and_html_answer_for_the_same_states() {
  let make = |md: &str| {
    let set = Set::read(&files(&[("page.view.html", "<p if=\"tone == 'odd'\">Odd</p><h1>{name}</h1>"), ("page.view.md", md)]), &[])
      .unwrap_or_else(|f| panic!("{f:?}"));
    (set.plan("page", &ty()).unwrap_or_else(|f| panic!("{f:?}")), set.text("page", &ty()).unwrap_or_else(|f| panic!("{f:?}")))
  };
  let (h, m) = make("# {name}\n<group if=\"tone == 'odd'\">\nOdd\n</group>\n");
  assert!(plan::agree(&h, &m).is_empty());
  let out = render::render(&m, &json!({"name": "a*b [x]", "tone": "good"}), &Reader::new("en-AU", "UTC", None, Moment(0)));
  assert!(out.starts_with("# a\\*b \\[x\\]"), "{out}");
  let (h, m) = make("# {name}\n");
  assert!(plan::agree(&h, &m)[0].to_string().contains("has a case for `tone` being `odd`"));
}

#[test]
fn money_and_times_compare_only_where_that_means_something() {
  assert!(html("<p if=\"at > at\">x</p><p>end</p>").ends_with("<p>end</p>"));
  refuses("<p if=\"cost > cost\">x</p>", "a.above(b)");
  refuses("<p if=\"cost.above(n)\">x</p>", "money is needed");
  assert!(!html("<p if=\"cost.above(cost)\">more</p>").contains("more"));
}

#[test]
fn a_live_view_does_only_what_a_browser_can() {
  let live = |src: &str| installed(&format!("<form live=\"at, n, tags, rows\">{src}</form>"), &["live"]);
  let says = |src: &str| live(src).map(|_| ()).unwrap_err();
  for src in ["<p>{at.ago()}</p>", "<p>{at}</p>", "<p title=\"{at.date()}\">x</p>", "<p if=\"at.day() == ''\">x</p>"] {
    assert!(says(src).contains("written for the reader on the server"), "{src}\n{}", says(src))
  }
  let press = |act: &str| {
    format!("<div each=\"r in rows\"><input type=\"hidden\" bind=\"r.id\"><button type=\"button\" on-click=\"{act}\">x</button></div>")
  };
  let made = |act: &str| surface_view::script::module(&live(&press(act)).unwrap());
  assert!(made("rows.move(r, -1)").contains("move(_0.rows,_1,-1)"));
  assert!(made("n = n - -1").contains("_0.n=(_0.n-(-1))"));
  assert!(made("r.name = 'x'").contains("(_0,_1)=>_1.name=\"x\""));
  assert!(says(&press("r = r")).contains("is a row of a list"));
  let top = surface_view::script::module(
    &live("<input type=\"number\" bind=\"n\" aria-label=\"N\"><button type=\"button\" on-click=\"n = 0\">x</button>").unwrap(),
  );
  assert!(top.contains("number((_0)=>_0.n,($,_0)=>_0.n=$)"), "{top}");
  assert!(top.contains("on(\"click\",(_0)=>_0.n=0)"), "{top}");
  for act in ["rows.push() rows.push()", "n = 1 2", "n 1 = 2", "add(r) r"] {
    assert!(says(&press(act)).contains("more after the end"), "{act}\n{}", says(&press(act)))
  }
}

#[test]
fn a_part_drawn_on_its_own_holds_its_own_kind() {
  let list = "<part name=\"Finder\"><param name=\"id\" default=\"f\"><div><Finder.List /></div></part><part name=\"Finder.List\"><param name=\"for\" default=\"{Finder.id}\"><ul id=\"{for}-list\"><children /></ul></part><part name=\"Finder.Item\"><li><children /></li></part>";
  let with = |src: &str| {
    Set::read(&files(&[("finder.view.html", list), ("page.view.html", src)]), &[])
      .unwrap()
      .plan("page", &ty())
      .map(|_| ())
      .map_err(|f| f[0].to_string())
  };
  assert_eq!(with("<Finder.List for=\"f\"><Finder.Item>x</Finder.Item></Finder.List>"), Ok(()));
  assert!(with("<Finder.Item>x</Finder.Item>").unwrap_err().contains("<Finder.Item> goes inside <Finder>"));
  assert!(with("<Finder.List>x</Finder.List>").unwrap_err().contains("or pass `for`"));
}

#[test]
fn a_form_is_known_by_its_address_or_else_by_its_page() {
  let sends = |src: &str| {
    installed(src, &["draft", "patch"])
      .unwrap()
      .sends
      .into_iter()
      .map(|s| (s.action, s.fields.into_keys().collect::<Vec<_>>().join(" ")))
      .collect::<Vec<_>>()
  };
  let form = |to: &str| format!("<form method=\"post\" action=\"{to}\"><input name=\"to\" aria-label=\"To\"></form>");
  assert_eq!(sends(&form("/sites/{name}/rename")), [("/sites/*/rename".into(), "to".into())]);
  assert_eq!(sends(&form("{href}")), [("page: *".into(), "to".into())]);
  assert_eq!(
    sends("<form method=\"post\" action=\"/x\"><input each=\"r in rows\" name=\"{r.id}\" aria-label=\"R\"></form>"),
    [("/x".into(), "*".into())]
  );
  let two = "<form id=\"f\" method=\"post\" action=\"/save\" draft=\"/draft\"><input name=\"to\" aria-label=\"To\"><button type=\"submit\" name=\"add\" formaction=\"/draft\">Add</button></form><button type=\"submit\" form=\"f\" formaction=\"/done\">Done</button><button type=\"submit\" form=\"other\" formaction=\"/no\">No</button>";
  assert_eq!(sends(two), ["/done", "/draft", "/save"].map(|to| (to.into(), "add to".into())));
}

#[test]
fn a_kept_page_waits_only_for_what_it_does_not_know() {
  let set = Set::read(&files(&[("page.view.html", "<ul><li each=\"p in goods\" id=\"{p.id}\"><b>{p.name}</b> <Chip if=\"p.now.left == 0\" tone=\"bad\">Gone</Chip><i title=\"{p.name} costs {p.now.cost}\">{p.now.cost}</i></li></ul><p>{at.time()}</p>")]), &[]).map_err(|f| f[0].to_string()).unwrap();
  let ty =
    Ty::read("Page", &json!({"goods": [{"id": "text", "name": "text", "now": {"left": "number", "cost": "money"}}], "at": "moment"}))
      .unwrap();
  let plan = set.plan("page", &ty).map_err(|f| f[0].to_string()).unwrap();
  let model = json!({"goods": [{"id": "a", "name": "<A>", "now": {LATER: "now:a"}}, {"id": "b", "name": "B", "now": {LATER: "now:b"}}], "at": 1_798_070_400});
  assert!(ty.holds(&model));
  let reader = |zone| Reader::new("en-AU", zone, None, Moment(1_798_074_000));
  let kept = kept::keep(&plan, &model, &reader("UTC"), 1000).unwrap();
  assert_eq!((kept.names().into_iter().collect::<Vec<_>>(), kept.waiting()), (vec!["now:a", "now:b"], 7));
  let known = |a: i64| {
    [
      ("now:a", json!({"left": a, "cost": {"minor": 250, "currency": "AUD"}})),
      ("now:b", json!({"left": 3, "cost": {"minor": 900, "currency": "AUD"}})),
    ]
    .into()
  };
  let sydney = kept.finish(&known(0), &reader("Australia/Sydney"), 1000).unwrap();
  assert!(
    sydney.contains("<b>&lt;A&gt;</b> <span data-tone=\"bad\">Gone</span><i title=\"&lt;A&gt; costs $2.50\">$2.50</i>")
      && sydney.matches("Gone").count() == 1,
    "{sydney}"
  );
  let perth = kept.finish(&known(5), &reader("Australia/Perth"), 1000).unwrap();
  assert!(!perth.contains("Gone") && perth.rsplit("<p>").next() != sydney.rsplit("<p>").next());
  assert!(kept.finish(&Default::default(), &reader("UTC"), 1000).unwrap().contains("<b>B</b>"));
  assert_eq!(kept.finish(&known(5), &reader("UTC"), 3), Err(Stopped));
}

#[test]
fn nothing_from_data_can_become_markup_or_script() {
  let nasty = "\"><script>alert(1)</script><!--' onload=x\u{0}</textarea></title>";
  let ty = Ty::read("Page", &json!({"x": "text", "list": [{"x": "text"}]})).unwrap();
  let draw = |src: &str, x: &str| {
    let set = Set::read(&files(&[("page.view.html", src)]), &["live".to_string()]).map_err(|f| f[0].to_string()).unwrap();
    let plan = set.plan("page", &ty).unwrap_or_else(|f| panic!("{src}: {}", f[0]));
    render::render(&plan, &json!({"x": x, "list": [{"x": x}]}), &Reader::new("en-AU", "UTC", None, Moment(0)))
  };
  for src in [
    "<p>{x}</p>",
    "<p title=\"{x}\">y</p>",
    "<p title=\"a {x} b\" data-x=\"{x}\">y</p>",
    "<a href=\"{x}\">y</a>",
    "<a href=\"/find?q={x}\">y</a>",
    "<textarea aria-label=\"y\">{x}</textarea>",
    "<ul><li each=\"i in list\" id=\"{i.x}\">{i.x}</li></ul>",
    "<p class=\"flex\" live=\"x\" >{x}</p>",
  ] {
    let out = draw(src, nasty).replace("><script type=\"application/json\">", ">");
    assert!(!out.to_lowercase().contains("<script>alert") && !out.contains("<!--") && !out.contains("\"><s"), "{src}\n{out}");
    assert_eq!(out.matches("</textarea").count(), src.matches("</textarea").count(), "{src}\n{out}");
  }
  for bad in [
    "javascript:alert(1)",
    " JaVaScRiPt:alert(1)",
    "java\tscript:alert(1)",
    "\u{1}javascript:alert(1)",
    "data:text/html,x",
    "vbscript:x",
    "//evil.com",
    "/\\evil.com",
    "\\\\evil.com",
    "/\t/evil.com",
  ] {
    for src in [
      "<a href=\"{x}\">y</a>",
      "<iframe src=\"{x}\" title=\"y\"></iframe>",
      "<blockquote cite=\"{x}\">y</blockquote>",
      "<img src=\"/a.png\" srcset=\"/a.png 1x, {x} 2x\" alt=\"y\">",
    ] {
      assert!(draw(src, bad).contains("about:invalid"), "{bad} {src}");
    }
  }
  assert_eq!(draw("<a href=\"/find?q={x}&amp;to=1\">y</a>", "a&b=c#d?/"), "<a href=\"/find?q=a%26b%3Dc%23d%3F%2F&amp;to=1\">y</a>");
  assert!(draw("<a href=\"/{x}/evil.com\">y</a>", "").contains("about:invalid"));
  assert_eq!(draw("<a href=\"/{x}/evil.com\">y</a>", "ok"), "<a href=\"/ok/evil.com\">y</a>");
  assert_eq!(
    draw("<img src=\"/a.png\" srcset=\"{x}\" alt=\"y\">", "/a.png 1x, /b.png 2x"),
    "<img src=\"/a.png\" alt=\"y\" srcset=\"/a.png 1x, /b.png 2x\">"
  );
}
#[test]
fn an_entity_is_the_character_it_stands_for() {
  assert_eq!(
    html("<p title=\"a &amp; b\">Q&amp;A, 1&nbsp;kg &lt;b&gt; &#8230; &#x2026; fish & chips</p>"),
    "<p title=\"a &amp; b\">Q&amp;A, 1\u{a0}kg &lt;b&gt; … … fish &amp; chips</p>"
  );
  refuses("<p>&zwnj;</p>", "write the character itself");
  refuses("<p>&#123;name}</p>", "write the character itself");
}
#[test]
fn a_mistake_in_a_stylesheet_is_refused() {
  let read = |css: &str| {
    let page = [("page.view.html", "<p class=\"root\">x</p>"), ("page.css", css)];
    Set::read(&files(&page), &[]).map(|_| ()).map_err(|f| f[0].to_string())
  };
  assert_eq!(read(".root { padding: var(--space-1); }"), Ok(()));
  for (css, says) in [
    (".root button { margin: 0; }", "reaches into <button>"),
    ("#root { margin: 0; }", "an id selector outranks"),
    (".root { margin: 0; } .root { padding: 0; }", "`.root` is written twice"),
    (".root { padding: var(--space-3); }", "there is no token `--space-3`"),
    (".root { color: red; }", "a colour is written here"),
    (".root { padding: 13px; }", "the length `13px` is off the scale"),
    (".root { margin-inline: 0; margin: 0; }", "`margin` undoes the `margin-inline` above it"),
  ] {
    assert!(read(css).is_err_and(|e| e.contains(says)), "{css} said {:?}", read(css))
  }
}
#[test]
fn a_letter_has_nothing_left_to_look_up() {
  let set = Set::read(&files(&[
        ("tokens.css", ":root { --space-1: 1px; --hue: 158; --ink: light-dark(oklch(0.25 0.02 var(--hue)), white); --gap: 1.5rem; } :root[data-scheme=\"dark\"] { --ink: red; }"),
        ("page.view.html", "<p class=\"root\">x</p>"), ("page.css", ".root { color: var(--ink); padding: var(--gap); }"),
    ]), &[]).map_err(|f| f[0].to_string()).unwrap();
  let plan = set.plan("page", &ty()).map_err(|f| f[0].to_string()).unwrap();
  let css = set.css.letter(&plan.comps.iter().cloned().collect(), &plan.utils.iter().cloned().collect()).unwrap();
  assert!(css.contains("page_root") && css.contains("24px") && css.contains('#'), "{css}");
  for word in ["var(", "oklch", "light-dark", "rem", "@layer", "red"] {
    assert!(!css.contains(word), "{word} in {css}");
  }
}

#[test]
fn a_number_in_a_joined_parameter_is_written_for_where_it_lands() {
  let card = "<part name=\"Card\"><param name=\"href\"><param name=\"label\"><a href=\"{href}\" id=\"row-{label}\">{label}</a></part>";
  let set = Set::read(&files(&[("card.view.html", card), ("page.view.html", "<Card href=\"/orders/{n}\" label=\"{n} of {n}\" />")]), &[]);
  let plan = set.unwrap_or_else(|f| panic!("{}", f[0])).plan("page", &ty()).unwrap_or_else(|f| panic!("{}", f[0]));
  let out = render::render(&plan, &json!({"n": 1284}), &Reader::new("en-AU", "UTC", None, Moment(0)));
  assert_eq!(out, "<a href=\"/orders/1284\" id=\"row-1284 of 1284\">1,284 of 1,284</a>");

  let set = Set::read(&files(&[("card.view.html", card), ("page.view.html", "<Card href=\"/at/{at}\" label=\"At {at}\" />")]), &[]);
  let plan = set.unwrap_or_else(|f| panic!("{}", f[0])).plan("page", &ty()).unwrap_or_else(|f| panic!("{}", f[0]));
  let out = render::render(&plan, &json!({"at": 1_798_070_400}), &Reader::new("en-AU", "UTC", None, Moment(0)));
  assert!(out.contains("href=\"/at/2026-12-24T00%3A00%3A00Z\""), "{out}");
  assert!(out.contains("id=\"row-At 2026-12-24T00:00:00Z\""), "{out}");
  assert!(!out.ends_with(">At 2026-12-24T00:00:00Z</a>"), "{out}");
}

#[test]
fn money_and_records_are_never_compared() {
  refuses("<p if=\"cost == cost\">x</p>", "cannot be compared");
}

#[test]
fn a_mistake_a_browser_would_hide_is_refused() {
  refuses("<form action=\"/a\"><form action=\"/b\"></form></form>", "a <form> cannot be inside a <form>");
  refuses("<a href=\"/a\"><a href=\"/b\">x</a></a>", "a <a> cannot be inside a <a>");
  refuses("<a href=\"/a\"><button>x</button></a>", "a <button> cannot be inside a <a>");
  let part = |p: &str| {
    let part = format!("<part name=\"Odd\">{p}<p>x</p></part>");
    Set::read(&files(&[("odd.view.html", &part), ("page.view.html", "<Odd />")]), &[]).err().map(|f| f[0].to_string()).unwrap_or_default()
  };
  assert!(part("<param name=\"many\" takes=\"number\" default=\"three\">").contains("the default is not a number"));
  assert!(part("<param name=\"many\" takes=\"bool\" default=\"yes\">").contains("the default is not"));
  assert_eq!(part("<param name=\"many\" takes=\"number\" default=\"3\">"), "");
}

#[test]
fn text_that_keeps_its_lines_keeps_them_in_any_element_inside() {
  assert_eq!(html("<pre><code>a\n  b</code></pre>"), "<pre><code>a\n  b</code></pre>");
}

#[test]
fn a_button_may_be_named_by_a_picture_or_another_element() {
  assert!(plan("<button aria-labelledby=\"x\"></button>").is_ok());
  assert!(plan("<button><img src=\"/a.png\" alt=\"Close\"></button>").is_ok());
  refuses("<button><img src=\"/a.png\" alt=\"\"></button>", "has no name");
}

#[test]
fn an_attribute_that_needs_a_word_is_given_one() {
  assert_eq!(html("<p draggable=\"{n == 1}\" hidden=\"{n == 1}\">x</p>"), "<p draggable=\"false\">x</p>");
  assert_eq!(
    html("<p draggable=\"{true}\" spellcheck=\"{false}\" hidden=\"{false}\">x</p>"),
    "<p draggable=\"true\" spellcheck=\"false\">x</p>"
  );
}

#[test]
fn a_stylesheet_says_where_it_is_broken() {
  let css = |name: &str, text: &str| {
    Set::read(&files(&[("page.view.html", "<p>x</p>"), (name, text)]), &[]).err().map(|f| f[0].to_string()).unwrap_or_default()
  };
  assert!(css("base.css", "body { margin: 0; }\np { margin: 0;").contains("base.css:2:1"), "{}", css("base.css", "body {} p {"));
  assert!(css("card.css", ".root { composes: other; }").contains("`composes` is refused"));
  assert_eq!(css("card.css", ".root[title=\"the button\"] { display: flex; }"), "");
  assert_eq!(css("card.css", "::view-transition-group(button) { display: flex; }"), "");
  assert!(css("card.css", ".root button { display: flex; }").contains("this reaches into <button>"));
  assert_eq!(css("card.css", ".root /* button */ { display: flex; }"), "");
  assert_eq!(css("card.css", ".root /* #id */ { padding: var(--space-1) /* !important */; }"), "");
  assert_eq!(css("base.css", "/* .x */ body /* .y */ { margin: 0; }"), "");
  assert!(css("card.css", ".root { margin: 0 !important; }").contains("`!important` is refused"));
  assert!(css("card.css", ".root /* c */ button { display: flex; }").contains("this reaches into <button>"));
  assert!(css("card.css", ".root /* c */ { margin: 0; } .root { padding: 0; }").contains("`.root` is written twice"));
  assert_eq!(css("card.css", ".root[title=\"a \\\" button\"] { display: flex; }"), "");
}

#[test]
fn a_view_cannot_hold_the_checker() {
  let mut part = String::from("<part name=\"Odd\"><let name=\"a0\" value=\"xxxxxxxx\">");
  for i in 0..40 {
    part += &format!("<let name=\"a{}\" value=\"{{a{i}}}{{a{i}}}\">", i + 1);
  }
  part += "<p>{a40}</p></part>";
  let began = std::time::Instant::now();
  let set = Set::read(&files(&[("odd.view.html", &part), ("page.view.html", "<Odd />")]), &[]).unwrap_or_else(|f| panic!("{}", f[0]));
  let said = set.plan("page", &ty()).err().unwrap();
  assert!(said.iter().any(|f| f.text.contains("too many pieces")), "{}", said[0]);
  assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());

  let twice = |i: usize| format!("<part name=\"P{i}\"><P{n} /><P{n} /></part>", n = i + 1);
  let mut all: Vec<_> = (0..40).map(|i| (format!("p{i}.view.html"), twice(i))).collect();
  all.push(("p40.view.html".into(), "<part name=\"P40\"><p>x</p></part>".into()));
  all.push(("page.view.html".into(), "<P0 />".into()));
  let set = Set::read(&Files::given(all), &[]).unwrap_or_else(|f| panic!("{}", f[0]));
  assert!(set.plan("page", &ty()).err().unwrap().iter().any(|f| f.text.contains("too many pieces")));
}

#[test]
fn a_live_field_may_have_any_name() {
  let ty = Ty::read("Page", &json!({"new": "number", "count": "number", "rows": [{"id": "text", "name": "text"}]})).unwrap();
  let src = "<form live=\"new, count, rows\"><p>{count.count('lamp', 'lamps')}</p><p>{new.count('a', 'b')}</p><p each=\"count in rows\"><input type=\"hidden\" bind=\"count.id\"><span>{count.name}</span></p></form>";
  let set = Set::read(&files(&[("page.view.html", src)]), &["live".to_string()]).unwrap_or_else(|f| panic!("{}", f[0]));
  let made = surface_view::script::module(&set.plan("page", &ty).unwrap_or_else(|f| panic!("{}", f[0])));
  for says in ["(_0)=>count(_0.count,\"lamp\",\"lamps\")", "(_0)=>count(_0.new,\"a\",\"b\")", "(_0,_1)=>_1.name"] {
    assert!(made.contains(says), "{made}")
  }
}

#[test]
fn a_mistake_in_a_long_text_is_named_where_it_is() {
  refuses("<p>\n  One {name}\n  and {'{'} two\n  and {nobody}</p>", "page.view.html:4:7");
  let md =
    Set::read(&files(&[("page.view.md", "# {name}\n\nIt costs {cost}.\n\nAsk {nobody}.\n")]), &[]).unwrap_or_else(|f| panic!("{}", f[0]));
  assert!(md.text("page", &ty()).err().unwrap()[0].to_string().contains("page.view.md:5:5"));
}

#[test]
fn svg_and_reserved_attributes_follow_the_pages_policy() {
  for (src, says) in [
    ("<svg OnLoad=\"alert(1)\"></svg>", "inline handler"),
    ("<svg Style=\"color:red\"></svg>", "inline style"),
    ("<svg style=\"color:red\"></svg>", "inline style"),
    ("<svg><use xlink:href=\"javascript:alert(1)\"></use></svg>", "xlink:href"),
    ("<svg><use XLINK:HREF=\"/assets/icons.svg#x\"></use></svg>", "xlink:href"),
    ("<svg><use HREF=\"javascript:alert(1)\"></use></svg>", "has no attribute `HREF`"),
    ("<svg><use href=\"javascript:alert(1)\"></use></svg>", "could run a script"),
    ("<svg bogus=\"1\"></svg>", "has no attribute `bogus`"),
    ("<div data-island=\"x\"></div>", "reserved for the framework"),
    ("<div data-ISLAND=\"x\"></div>", "reserved for the framework"),
    ("<div data-live=\"page\"></div>", "reserved for the framework"),
    ("<div data-l=\"0\"></div>", "reserved for the framework"),
    ("<div data-from=\"/x\"></div>", "reserved for the framework"),
    ("<div data-draft=\"/x\"></div>", "reserved for the framework"),
    ("<div data-stream=\"/x\"></div>", "reserved for the framework"),
    ("<div data-refresh=\"5\"></div>", "reserved for the framework"),
    ("<div data-holds=\"a\"></div>", "reserved for the framework"),
    ("<div data-dev=\"1\"></div>", "reserved for the framework"),
    ("<div data-build=\"1\"></div>", "reserved for the framework"),
    ("<button data-on=\"click:x\">x</button>", "reserved for the framework"),
    ("<div data-arrives=\"javascript:alert(1)\"></div>", "could run a script"),
    ("<a href=\"//evil.com\">x</a>", "protocol-relative"),
    ("<a href=\"/\\evil.com\">x</a>", "protocol-relative"),
    ("<a href=\"\\\\evil.com\">x</a>", "protocol-relative"),
    ("<a href=\" / /evil.com\">x</a>", "protocol-relative"),
    ("<blockquote cite=\"javascript:alert(1)\">x</blockquote>", "could run a script"),
    ("<blockquote cite=\"//evil.com\">x</blockquote>", "protocol-relative"),
    ("<img src=\"/a.png\" srcset=\"/a.png 1x, javascript:alert(1) 2x\" alt=\"x\">", "srcset"),
    ("<img src=\"/a.png\" srcset=\"/a.png 1x, //evil.com/b.png 2x\" alt=\"x\">", "srcset"),
  ] {
    refuses(src, says);
  }
  assert!(
    plan("<svg viewBox=\"0 0 16 16\" preserveAspectRatio=\"none\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M0 0h16\" stroke-width=\"2\" transform=\"translate(1 1)\" /><use href=\"/assets/icons.svg#x\" /></svg>")
      .is_ok()
  );
  assert!(plan("<a data-on href=\"/x\">x</a>").is_ok());
  assert!(plan("<img src=\"/a.png\" srcset=\"/a.png 1x, https://example.com/b.png 2x\" alt=\"x\">").is_ok());
}

#[test]
fn an_empty_runtime_attribute_is_omitted_like_a_written_one() {
  let ty = Ty::read("Page", &json!({"x": "text"})).unwrap();
  let src = "<p aria-describedby=\"{x}\" aria-current=\"{x}\" title=\"{x}\" data-x=\"{x}\">y</p><input aria-label=\"Q\" value=\"{x}\"><img src=\"/a.png\" alt=\"{x}\">";
  let set = Set::read(&files(&[("page.view.html", src)]), &[]).unwrap_or_else(|f| panic!("{}", f[0]));
  let plan = set.plan("page", &ty).unwrap_or_else(|f| panic!("{}", f[0]));
  let reader = Reader::new("en-AU", "UTC", None, Moment(0));
  let empty = render::render(&plan, &json!({"x": ""}), &reader);
  assert_eq!(empty, "<p data-x>y</p><input aria-label=\"Q\" value><img src=\"/a.png\" alt>");
  assert_eq!(in_two(&plan, &json!({"x": ""}), &reader), empty);
  let filled = render::render(&plan, &json!({"x": "ok"}), &reader);
  assert_eq!(
    filled,
    "<p aria-describedby=\"ok\" aria-current=\"ok\" title=\"ok\" data-x=\"ok\">y</p><input aria-label=\"Q\" value=\"ok\"><img src=\"/a.png\" alt=\"ok\">"
  );
}
