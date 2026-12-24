use crate::{
    Fault, Files, Pos, hint,
    html::{El, Node},
};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
pub enum Takes {
    Text,
    Number,
    Bool,
    List,
    Moment,
    Money,
    View,
    Values(Vec<String>),
}
impl Takes {
    pub fn name(&self) -> String {
        match self {
            Takes::Text => "text".into(),
            Takes::Number => "a number".into(),
            Takes::Bool => "true or false".into(),
            Takes::List => "a list".into(),
            Takes::Moment => "a moment".into(),
            Takes::Money => "money".into(),
            Takes::View => "a drawn view".into(),
            Takes::Values(v) => v.iter().filter(|v| !v.is_empty()).cloned().collect::<Vec<_>>().join(", "),
        }
    }
}

#[derive(Clone)]
pub struct Param {
    pub name: String,
    pub takes: Takes,
    pub default: Option<String>,
    pub auto: bool,
    pub pos: Pos,
}

pub struct Def {
    pub name: String,
    pub stem: String,
    pub file: String,
    pub params: Vec<Param>,
    pub lets: Vec<(String, String, Pos)>,
    pub kids: Rc<Vec<Node>>,
    pub required: bool,
    pub once: bool,
    pub reads: Vec<String>,
    pub about: String,
    pub pos: Pos,
}

impl Def {
    pub fn root(&self) -> &str {
        self.name.split('.').next().unwrap()
    }
    pub fn is_tag(&self) -> bool {
        !self.name.starts_with(|c: char| c.is_uppercase())
    }
    pub fn param(&self, n: &str) -> Option<&Param> {
        self.params.iter().find(|p| p.name == n)
    }
    pub fn tops(&self) -> impl Iterator<Item = &El> {
        self.kids.iter().filter_map(|n| match n {
            Node::El(e) if e.tag != "children" => Some(e),
            _ => None,
        })
    }
}

pub fn kebab(s: &str) -> String {
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            o.push('-')
        }
        o.extend(c.to_lowercase())
    }
    o
}

/// Reads the parts a file declares. A file with none is a page.
pub fn read(file: &str, stem: &str, nodes: &[Node], out: &mut BTreeMap<String, Rc<Def>>, bad: &mut Vec<Fault>) -> bool {
    let parts: Vec<&El> = nodes
        .iter()
        .filter_map(|n| match n {
            Node::El(e) if e.tag == "part" => Some(e),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        return false;
    }
    let mut fault = |pos: Pos, text: String, help: Option<String>| bad.push(Fault::new(file, pos, "component", text, help));
    for n in nodes {
        if let Node::El(e) = n
            && e.tag != "part"
        {
            fault(e.pos, format!("<{}> is outside every <part>", e.tag), Some("a file holds parts or a page, not both".into()))
        }
    }
    for (i, e) in parts.iter().enumerate() {
        let Some(name) = e.text("name").filter(|n| !n.is_empty()).map(String::from) else {
            fault(e.pos, "a part needs a name".into(), None);
            continue;
        };
        for a in &e.attrs {
            if !["name", "required", "once", "reads", "about"].contains(&a.name.as_str()) {
                fault(a.pos, format!("a part has no `{}`", a.name), Some("it takes name, required, once, reads and about".into()))
            }
        }
        if i == 0 && kebab(&name) != stem {
            fault(
                e.pos,
                format!("<{name}> belongs in {}.view.html", kebab(name.split('.').next().unwrap())),
                Some("a component is found by its file's name".into()),
            )
        }
        if let Some((root, _)) = name.split_once('.')
            && !parts.iter().any(|p| p.text("name") == Some(root))
        {
            fault(e.pos, format!("<{name}> has no <{root}> in this file"), Some("a component and its parts live together".into()))
        }
        let (mut params, mut lets, mut kids) = (vec![], vec![], vec![]);
        for n in e.kids.iter() {
            match n {
                Node::El(p) if p.tag == "param" => {
                    let known = ["name", "takes", "values", "default", "auto"];
                    for a in &p.attrs {
                        if !known.contains(&a.name.as_str()) {
                            fault(a.pos, format!("a param has no `{}`", a.name), hint(&a.name, known))
                        }
                    }
                    let takes = match (p.text("values"), p.text("takes").unwrap_or("text")) {
                        (Some(v), _) => Takes::Values(
                            v.split_whitespace().map(String::from).chain((p.text("default") == Some("")).then(String::new)).collect(),
                        ),
                        (_, "text") => Takes::Text,
                        (_, "number") => Takes::Number,
                        (_, "bool") => Takes::Bool,
                        (_, "list") => Takes::List,
                        (_, "moment") => Takes::Moment,
                        (_, "money") => Takes::Money,
                        (_, "view") => Takes::View,
                        (_, o) => {
                            fault(
                                p.pos,
                                format!("a param cannot take `{o}`"),
                                hint(o, ["text", "number", "bool", "list", "moment", "money", "view"]),
                            );
                            continue;
                        }
                    };
                    let default = p.text("default").map(String::from).or((takes == Takes::Bool).then(|| "false".into()));
                    if let (Takes::Values(vs), Some(d)) = (&takes, &default)
                        && !d.contains('{')
                        && !vs.contains(d)
                    {
                        fault(p.pos, format!("the default `{d}` is not one of its values"), hint(d, vs))
                    }
                    params.push(Param {
                        name: p.text("name").unwrap_or("").into(),
                        takes,
                        default,
                        auto: p.get("auto").is_some(),
                        pos: p.pos,
                    });
                }
                Node::El(l) if l.tag == "let" => {
                    lets.push((l.text("name").unwrap_or("").to_string(), l.text("value").unwrap_or("").to_string(), l.pos))
                }
                n => kids.push(n.clone()),
            }
        }
        let def = Def {
            stem: stem.into(),
            file: file.into(),
            params,
            lets,
            kids: Rc::new(kids),
            required: e.get("required").is_some(),
            once: e.get("once").is_some(),
            reads: e.text("reads").unwrap_or("").split_whitespace().map(String::from).collect(),
            about: e.text("about").unwrap_or("").into(),
            pos: e.pos,
            name: name.clone(),
        };
        if let Some(was) = out.insert(name.clone(), Rc::new(def)) {
            fault(e.pos, format!("<{name}> is already defined in {}", was.file), Some("rename one of them".into()))
        }
    }
    true
}

/// What there is to compose: read this before writing markup.
pub fn list(defs: &BTreeMap<String, Rc<Def>>, files: &Files) -> String {
    let mut o = String::new();
    for d in defs.values() {
        o += &format!(
            "{}<{}>{}{}\n",
            if d.name.contains('.') { "  " } else { "" },
            d.name,
            if d.required { " required" } else { "" },
            if d.about.is_empty() { String::new() } else { format!("  {}", d.about) }
        );
        if !d.name.contains('.')
            && let Some(at) = files.0.get(&d.file).and_then(|f| f.over.as_ref())
        {
            o += &format!("      yours, in place of {}\n", at.display())
        }
        for p in &d.params {
            o += &format!(
                "      {}: {}{}\n",
                p.name,
                p.takes.name(),
                if p.auto {
                    ", made for you".into()
                } else {
                    match p.default.as_deref() {
                        None => ", required".into(),
                        Some("") => String::new(),
                        Some(s) => format!(", {s} unless set"),
                    }
                }
            )
        }
    }
    o
}

pub const TAGS: &[&str] = &[
    "div",
    "span",
    "p",
    "a",
    "form",
    "input",
    "select",
    "option",
    "optgroup",
    "textarea",
    "button",
    "label",
    "fieldset",
    "legend",
    "ul",
    "ol",
    "li",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "th",
    "td",
    "section",
    "header",
    "footer",
    "main",
    "nav",
    "aside",
    "h1",
    "h2",
    "h3",
    "h4",
    "strong",
    "em",
    "small",
    "code",
    "dl",
    "dt",
    "dd",
    "details",
    "summary",
    "dialog",
    "output",
    "progress",
    "meter",
    "time",
    "svg",
    "path",
    "img",
    "br",
    "hr",
    "template",
    "article",
    "pre",
    "use",
    "g",
    "rect",
    "circle",
    "line",
    "polyline",
    "kbd",
    "search",
    "figure",
    "figcaption",
    "caption",
    "menu",
    "mark",
    "blockquote",
    "noscript",
    "b",
    "i",
    "s",
    "del",
    "ins",
    "sub",
    "sup",
    "samp",
    "address",
    "iframe",
    "ellipse",
    "polygon",
    "text",
    "tspan",
    "defs",
];
const SVG: &[&str] = &["svg", "path", "use", "g", "rect", "circle", "line", "polyline", "ellipse", "polygon", "text", "tspan", "defs"];
const EVERY: &[&str] = &[
    "id",
    "class",
    "title",
    "hidden",
    "lang",
    "dir",
    "tabindex",
    "role",
    "popover",
    "inert",
    "autofocus",
    "translate",
    "spellcheck",
    "autocapitalize",
    "enterkeyhint",
    "inputmode",
    "draggable",
    "live",
    "bind",
    "if",
    "each",
    "from",
    "stream",
    "version",
    "style",
];

/// The attributes HTML and this framework define for a tag. Anything else is a typing mistake.
pub fn takes(tag: &str) -> Vec<&'static str> {
    let own: &[&str] = match tag {
        "template" => &["into", "at", "move", "gone", "region"],
        "a" => &["href", "target", "rel", "download", "hreflang", "type"],
        "form" => &[
            "action",
            "method",
            "enctype",
            "novalidate",
            "autocomplete",
            "target",
            "name",
            "native",
            "unsaved",
            "filter",
            "draft",
            "guess",
        ],
        "input" => &[
            "type",
            "name",
            "value",
            "checked",
            "disabled",
            "required",
            "readonly",
            "placeholder",
            "autocomplete",
            "min",
            "max",
            "step",
            "minlength",
            "maxlength",
            "pattern",
            "multiple",
            "accept",
            "list",
            "form",
            "size",
            "inputmode",
        ],
        "select" => &["name", "disabled", "required", "multiple", "size", "form", "autocomplete"],
        "option" | "optgroup" => &["value", "selected", "disabled", "label"],
        "textarea" => &[
            "name",
            "disabled",
            "required",
            "readonly",
            "placeholder",
            "rows",
            "cols",
            "minlength",
            "maxlength",
            "wrap",
            "form",
            "autocomplete",
        ],
        "button" => &[
            "type",
            "name",
            "value",
            "disabled",
            "form",
            "formaction",
            "formmethod",
            "formnovalidate",
            "command",
            "commandfor",
            "popovertarget",
            "popovertargetaction",
        ],
        "label" | "output" => &["for", "name", "form"],
        "fieldset" => &["disabled", "name", "form"],
        "th" | "td" => &["scope", "colspan", "rowspan", "headers"],
        "ol" => &["start", "reversed", "type"],
        "li" => &["value"],
        "details" => &["open", "name"],
        "dialog" => &["open", "closedby"],
        "progress" | "meter" => &["value", "max", "min", "low", "high", "optimum"],
        "time" => &["datetime"],
        "img" => &["src", "alt", "width", "height", "srcset", "sizes", "loading", "decoding", "fetchpriority"],
        "iframe" => &["src", "name", "width", "height", "loading"],
        "blockquote" | "del" | "ins" => &["cite"],
        _ => &[],
    };
    own.iter().chain(EVERY).copied().collect()
}
pub fn known(tag: &str, attr: &str) -> bool {
    SVG.contains(&tag) || ["data-", "aria-", "on-"].iter().any(|p| attr.starts_with(p)) || attr == "refresh" || takes(tag).contains(&attr)
}
