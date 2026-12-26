use axum::http::Uri;

#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum Format {
  #[default]
  Page,
  Patch,
  Markdown,
}
pub(super) const FORMAT: &str = "_format";
impl Format {
  pub(super) fn split(uri: &Uri) -> (Format, Uri) {
    if uri.scheme().is_none() && uri.authority().is_none() && uri.query().is_none_or(|q| !q.contains(FORMAT)) {
      return (Format::Page, uri.clone());
    }
    let mut f = Format::Page;
    let rest: Vec<&str> = uri
      .query()
      .unwrap_or("")
      .split('&')
      .filter(|x| !x.is_empty())
      .filter(|x| match x.split_once('=') {
        Some((FORMAT, v)) => {
          f = match v {
            "patch" => Format::Patch,
            "md" => Format::Markdown,
            _ => Format::Page,
          };
          false
        }
        _ => true,
      })
      .collect();
    let to = if rest.is_empty() { uri.path().to_string() } else { format!("{}?{}", uri.path(), rest.join("&")) };
    (f, to.parse().unwrap_or_else(|_| uri.clone()))
  }
  pub(super) fn on(self, address: &str) -> String {
    let name = match self {
      Format::Page => return address.into(),
      Format::Patch => "patch",
      Format::Markdown => "md",
    };
    let (at, mark) = address.split_once('#').map_or((address, String::new()), |(a, m)| (a, format!("#{m}")));
    format!("{at}{}{FORMAT}={name}{mark}", if at.contains('?') { '&' } else { '?' })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_format_is_taken_out_of_an_address_and_put_back() {
    let split = |a: &str| {
      let (f, u) = Format::split(&a.parse().unwrap());
      (f == Format::Patch, u.to_string())
    };
    assert_eq!(split("/a?q=1&_format=patch&r=%262"), (true, "/a?q=1&r=%262".into()));
    assert_eq!(split("/a?_format=patch"), (true, "/a".into()));
    assert_eq!(split("/a?_format=other"), (false, "/a".into()));
    assert_eq!(split("/a?my_format=patch"), (false, "/a?my_format=patch".into()));
    assert_eq!(split("/a?q=1"), (false, "/a?q=1".into()));
    assert_eq!(split("https://app.test/a?q=1"), (false, "/a?q=1".into()));
    assert_eq!(Format::Patch.on("/a#b"), "/a?_format=patch#b");
    assert_eq!(Format::Patch.on("/a?q=1"), "/a?q=1&_format=patch");
    assert_eq!(Format::Page.on("/a"), "/a");
  }
}
