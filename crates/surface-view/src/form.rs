use crate::{Shape, Ty};
use serde_json::{Map, Value};

pub fn decode(s: &Shape, pairs: &[(String, String)]) -> Value {
    obj(s, &pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>())
}

fn obj(s: &Shape, p: &[(&str, &str)]) -> Value {
    let mut m = Map::new();
    for (n, t) in &s.fields {
        let mine: Vec<(&str, &str)> = p
            .iter()
            .filter_map(|(k, v)| k.strip_prefix(n.as_str()).filter(|r| r.is_empty() || r.starts_with(['.', '['])).map(|r| (r, *v)))
            .collect();
        let v = match t {
            Ty::Bool => (!mine.is_empty()).into(),
            Ty::Int | Ty::Moment => mine.first().and_then(|x| x.1.parse::<i64>().ok()).map_or(s.blank[n].clone(), Value::from),
            Ty::Str | Ty::Enum(..) => mine.first().map_or(s.blank[n].clone(), |x| x.1.into()),
            Ty::Money | Ty::View | Ty::Wrong => s.blank[n].clone(),
            Ty::Struct(s) => obj(s, &mine.iter().map(|(k, v)| (k.trim_start_matches('.'), *v)).collect::<Vec<_>>()),
            Ty::List(t) => match &**t {
                Ty::Struct(s) => {
                    let mut ids: Vec<&str> = vec![];
                    for (k, _) in &mine {
                        if let Some(i) = k.strip_prefix('[').and_then(|k| k.split_once(']'))
                            && !ids.contains(&i.0)
                        {
                            ids.push(i.0)
                        }
                    }
                    ids.iter()
                        .map(|i| {
                            let mut r = obj(
                                s,
                                &mine
                                    .iter()
                                    .filter_map(|(k, v)| k.strip_prefix('[')?.strip_prefix(i)?.strip_prefix("].").map(|k| (k, *v)))
                                    .collect::<Vec<_>>(),
                            );
                            r["id"] = (*i).into();
                            r
                        })
                        .collect()
                }
                _ => mine.iter().map(|x| Value::from(x.1)).collect(),
            },
        };
        m.insert(n.clone(), v);
    }
    Value::Object(m)
}
