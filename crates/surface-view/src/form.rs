use crate::{Shape, Ty};
use serde_json::{Map, Value};

pub fn decode(s: &Shape, pairs: &[(String, String)]) -> Value {
    obj(s, &pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>())
}

fn scalar(t: &Ty, v: &str) -> Option<Value> {
    match t {
        Ty::Bool => Some((!matches!(v, "" | "false" | "0")).into()),
        Ty::Int | Ty::Moment => v.parse::<i64>().ok().map(Value::from),
        Ty::Str => Some(Value::from(v)),
        Ty::Enum(_, vs) => vs.iter().any(|x| x == v).then(|| Value::from(v)),
        _ => None,
    }
}

fn obj(s: &Shape, p: &[(&str, &str)]) -> Value {
    let mut m = Map::new();
    for (n, t) in &s.fields {
        let exact = || p.iter().filter_map(|(k, v)| (*k == n).then_some(*v));
        let v = match t {
            Ty::Bool => exact().any(|v| !matches!(v, "" | "false" | "0")).into(),
            Ty::Int | Ty::Moment => exact().next().and_then(|v| v.parse::<i64>().ok()).map_or_else(|| s.blank[n].clone(), Value::from),
            Ty::Str => exact().next().map_or_else(|| s.blank[n].clone(), Value::from),
            Ty::Enum(_, vs) => exact().next().filter(|v| vs.iter().any(|x| x == v)).map_or_else(|| s.blank[n].clone(), Value::from),
            Ty::Money | Ty::View | Ty::Wrong => s.blank[n].clone(),
            Ty::Struct(sub) => {
                let nested: Vec<(&str, &str)> =
                    p.iter().filter_map(|(k, v)| k.strip_prefix(n.as_str())?.strip_prefix('.').map(|r| (r, *v))).collect();
                obj(sub, &nested)
            }
            Ty::List(item) => match &**item {
                Ty::Struct(sub) => {
                    let mine: Vec<(&str, &str)> =
                        p.iter().filter_map(|(k, v)| k.strip_prefix(n.as_str()).filter(|r| r.starts_with('[')).map(|r| (r, *v))).collect();
                    let mut ids: Vec<&str> = vec![];
                    for (k, _) in &mine {
                        if let Some(i) = k.strip_prefix('[').and_then(|k| k.split_once(']'))
                            && !ids.contains(&i.0)
                        {
                            ids.push(i.0)
                        }
                    }
                    let id_field = sub.fields.iter().find(|(f, _)| f == "id");
                    ids.iter()
                        .map(|i| {
                            let mut r = obj(
                                sub,
                                &mine
                                    .iter()
                                    .filter_map(|(k, v)| k.strip_prefix('[')?.strip_prefix(i)?.strip_prefix("].").map(|k| (k, *v)))
                                    .collect::<Vec<_>>(),
                            );
                            if let Some((_, id_ty)) = id_field
                                && let Some(v) = scalar(id_ty, i)
                            {
                                r["id"] = v;
                            }
                            r
                        })
                        .collect()
                }
                item => exact().filter_map(|v| scalar(item, v)).collect(),
            },
        };
        m.insert(n.clone(), v);
    }
    Value::Object(m)
}
