use crate::shelf::Sharded;
use memchr::memmem::Finder;
use std::{
  borrow::Cow,
  hash::{BuildHasher, DefaultHasher, Hash, Hasher, RandomState},
  sync::{Arc, Mutex, OnceLock},
};
use surface_view::ir::VOID;

pub(crate) struct Outline {
  whole: u64,
  marks: Vec<(u64, u64)>,
  root_same: Option<Arc<str>>,
}

pub(crate) struct Drawn<'a> {
  pub html: Cow<'a, str>,
  outline: OnceLock<Option<Arc<Outline>>>,
  short: Mutex<Option<(u64, Arc<str>)>>,
}
impl<'a> Drawn<'a> {
  pub(crate) fn new(html: impl Into<Cow<'a, str>>) -> Drawn<'a> {
    Drawn { html: html.into(), outline: OnceLock::new(), short: Mutex::default() }
  }
}

const K: u64 = 0xa076_1d64_78bd_642e;
const P: u64 = 0xe703_7ed1_a0b4_28da;
const HEX: &[u8; 16] = b"0123456789abcdef";

#[inline]
fn hex_u64(mut n: u64) -> String {
  if n == 0 {
    return "0".into();
  }
  let mut buf = [0u8; 16];
  let mut i = 16usize;
  while n > 0 {
    i -= 1;
    buf[i] = HEX[(n & 0xf) as usize];
    n >>= 4;
  }
  std::str::from_utf8(&buf[i..]).unwrap().to_owned()
}

#[inline(always)]
fn mix64(a: u64, b: u64) -> u64 {
  let r = (a as u128).wrapping_mul(b as u128);
  (r as u64) ^ ((r >> 64) as u64)
}

pub(crate) struct Keyed(u64, u64);

pub(crate) struct FastHasher {
  state: u64,
  k1: u64,
}

impl Hasher for FastHasher {
  #[inline]
  fn write(&mut self, mut bytes: &[u8]) {
    let mut s = self.state;
    let k1 = self.k1;
    let len = bytes.len() as u64;
    while bytes.len() >= 16 {
      let a = u64::from_le_bytes(bytes[..8].try_into().unwrap());
      let b = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
      s = mix64(s ^ a, k1 ^ b);
      bytes = &bytes[16..];
    }
    if bytes.len() >= 8 {
      let a = u64::from_le_bytes(bytes[..8].try_into().unwrap());
      s = mix64(s ^ a, k1);
      bytes = &bytes[8..];
    }
    if !bytes.is_empty() {
      let mut tail = 0u64;
      for (i, &b) in bytes.iter().enumerate() {
        tail |= (b as u64) << (i * 8);
      }
      s = mix64(s ^ tail, k1 ^ P);
    }
    self.state = mix64(s ^ len, k1 ^ K);
  }
  #[inline]
  fn write_u64(&mut self, i: u64) {
    self.state = mix64(self.state ^ i, self.k1 ^ K);
  }
  #[inline]
  fn finish(&self) -> u64 {
    mix64(self.state, self.k1 ^ P)
  }
}

impl BuildHasher for Keyed {
  type Hasher = FastHasher;
  #[inline]
  fn build_hasher(&self) -> FastHasher {
    FastHasher { state: self.0, k1: self.1 }
  }
}

impl Keyed {
  fn new(key: Option<&[u8]>) -> Keyed {
    let (k0, k1) = match key {
      Some(k) => {
        let mut h0 = DefaultHasher::new();
        (0u8, k).hash(&mut h0);
        let mut h1 = DefaultHasher::new();
        (1u8, k).hash(&mut h1);
        (h0.finish(), h1.finish())
      }
      None => {
        let s = RandomState::new();
        (s.hash_one(0u64), s.hash_one(1u64))
      }
    };
    Keyed(k0, k1 | 1)
  }
  #[inline]
  fn mix(&self, a: u64, b: &str) -> u64 {
    let mut h = self.build_hasher();
    h.write_u64(a);
    h.write(b.as_bytes());
    h.finish()
  }
  #[inline]
  fn hash_u128(&self, s: &str) -> u128 {
    let mut bytes = s.as_bytes();
    let len = bytes.len() as u64;
    let mut s0 = self.0;
    let mut s1 = self.0 ^ P;
    let k0 = self.1;
    let k1 = (self.1 ^ K) | 1;
    while bytes.len() >= 16 {
      let a = u64::from_le_bytes(bytes[..8].try_into().unwrap());
      let b = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
      s0 = mix64(s0 ^ a, k0 ^ b);
      s1 = mix64(s1 ^ b, k1 ^ a);
      bytes = &bytes[16..];
    }
    if bytes.len() >= 8 {
      let a = u64::from_le_bytes(bytes[..8].try_into().unwrap());
      s0 = mix64(s0 ^ a, k0);
      s1 = mix64(s1 ^ a, k1);
      bytes = &bytes[8..];
    }
    if !bytes.is_empty() {
      let mut tail = 0u64;
      for (i, &b) in bytes.iter().enumerate() {
        tail |= (b as u64) << (i * 8);
      }
      s0 = mix64(s0 ^ tail, k0 ^ P);
      s1 = mix64(s1 ^ tail, k1 ^ K);
    }
    let lo = mix64(mix64(s0 ^ len, k0 ^ K), k0 ^ P);
    let hi = mix64(mix64(s1 ^ len, k1 ^ P), k1 ^ K);
    ((hi as u128) << 64) | (lo as u128)
  }
}

pub(crate) struct Held {
  by: Keyed,
  kept: Sharded<u64, Arc<Outline>>,
  raw: Sharded<u128, Arc<Outline>>,
  id: Name,
  key: Name,
  live: Finder<'static>,
  stream: Finder<'static>,
}

pub(crate) struct Sent {
  pub is: String,
  pub short: Option<Arc<str>>,
}

struct KeyedOpen<'a> {
  hasher: FastHasher,
  is_id: bool,
  key: &'a str,
  prev: Option<usize>,
}

struct Open<'a> {
  tag: &'a str,
  from: usize,
  path: u64,
  nodes: u64,
  keyed: Option<KeyedOpen<'a>>,
}

pub(crate) fn tag_end(s: &str) -> Option<usize> {
  let mut quote = 0u8;
  for (i, b) in s.bytes().enumerate() {
    if quote != 0 {
      if b == quote {
        quote = 0;
      }
    } else if b == b'"' || b == b'\'' {
      quote = b;
    } else if b == b'>' {
      return Some(i);
    }
  }
  None
}

const SMALL: usize = 1024;
const SPARE: usize = 48;

struct Name(Finder<'static>);
impl Name {
  fn new(start: &'static str) -> Name {
    Name(Finder::new(start))
  }
  fn of<'a>(&self, tag: &'a str) -> Option<&'a str> {
    let from = self.0.find(tag.as_bytes())? + self.0.needle().len();
    tag[from..].split_once('"').map(|x| x.0)
  }
}

impl Held {
  pub(crate) fn new(most: usize, key: Option<&[u8]>) -> Held {
    Held {
      by: Keyed::new(key),
      kept: Sharded::new(most),
      raw: Sharded::new(most),
      id: Name::new(" id=\""),
      key: Name::new(" data-key=\""),
      live: Finder::new(" data-live=\""),
      stream: Finder::new(" data-stream=\""),
    }
  }

  fn moves(&self, s: &str) -> bool {
    let b = s.as_bytes();
    self.live.find(b).is_some() || self.stream.find(b).is_some()
  }

  pub(crate) fn send(&self, d: &Drawn<'_>, had: Option<&str>, small: bool) -> Option<Sent> {
    let html = &*d.html;
    if html.len() < SMALL {
      return (small && !self.moves(html)).then(|| Sent { is: hex_u64(self.by.hash_one(html)), short: None });
    }
    let had = had.and_then(|h| u64::from_str_radix(h, 16).ok()).and_then(|h| self.kept.find(h));
    let mut first = None;
    let raw_key = if d.outline.get().is_none() { Some(self.by.hash_u128(html)) } else { None };
    if let Some(rk) = raw_key
      && let Some(cached) = self.raw.find(rk)
    {
      let _ = d.outline.set(Some(cached.clone()));
      self.kept.keep_if_stale(cached.whole, cached.clone(), cached.marks.len());
      let short = match had {
        None => None,
        Some(had) => {
          if had.whole == cached.whole
            && let Some(same) = &cached.root_same
          {
            Some(same.clone())
          } else {
            let s: Arc<str> = self.outline(html, Some(&had))?.1.into();
            *d.short.lock().unwrap() = Some((had.whole, s.clone()));
            Some(s)
          }
        }
      };
      return Some(Sent { is: hex_u64(cached.whole), short });
    }
    let outline = d
      .outline
      .get_or_init(|| {
        let (outline, short) = self.outline(html, had.as_deref())?;
        first = Some(short);
        Some(Arc::new(outline))
      })
      .clone()?;
    if let Some(rk) = raw_key {
      self.raw.keep_if_stale(rk, outline.clone(), outline.marks.len());
    }
    self.kept.keep_if_stale(outline.whole, outline.clone(), outline.marks.len());
    let short = had.and_then(|had| {
      if let Some((_, s)) = d.short.lock().unwrap().as_ref().filter(|l| l.0 == had.whole) {
        return Some(s.clone());
      }
      if had.whole == outline.whole
        && let Some(same) = &outline.root_same
      {
        return Some(same.clone());
      }
      let s: Arc<str> = match first {
        Some(s) => s.into(),
        None => self.outline(html, Some(&had))?.1.into(),
      };
      *d.short.lock().unwrap() = Some((had.whole, s.clone()));
      Some(s)
    });
    Some(Sent { is: hex_u64(outline.whole), short })
  }

  fn outline(&self, html: &str, had: Option<&Outline>) -> Option<(Outline, String)> {
    let mut open: Vec<Open<'_>> = vec![Open { tag: "", from: 0, path: 0, nodes: 0, keyed: None }];
    let mut keyed_top: Option<usize> = None;
    let (mut marks, mut short, mut at, mut roots, mut told) =
      (vec![], String::with_capacity(if had.is_some() { html.len() } else { 0 }), 0, 0, 0);
    let mut tell = |open: &mut [Open<'_>], top: Option<usize>, to: usize| {
      if let Some(idx) = top
        && let Some(k) = open[idx].keyed.as_mut()
      {
        k.hasher.write(&html.as_bytes()[told..to]);
      }
      told = to;
    };
    let said = |short: &mut String, s: &str| {
      if had.is_some() {
        short.push_str(s)
      }
    };
    while at < html.len() {
      let Some(lt) = html[at..].find('<') else {
        let on = open.last_mut()?;
        on.nodes = self.by.mix(on.nodes, "#");
        said(&mut short, &html[at..]);
        tell(&mut open, keyed_top, html.len());
        break;
      };
      if lt > 0 {
        let on = open.last_mut()?;
        on.nodes = self.by.mix(on.nodes, "#");
        said(&mut short, &html[at..at + lt]);
      }
      let from = at + lt;
      if html[from..].starts_with("<!--") {
        let end = html[from + 4..].find("-->")?;
        let to = from + 4 + end + 3;
        said(&mut short, &html[from..to]);
        at = to;
        continue;
      }
      let to = from + tag_end(&html[from..])? + 1;
      let all = &html[from..to];
      at = to;
      if all.starts_with("</") {
        said(&mut short, all);
        if open.last()?.keyed.is_some() {
          tell(&mut open, keyed_top, to);
        }
        let done = open.pop().filter(|o| !open.is_empty() && all[2..].strip_prefix(o.tag) == Some(">"))?;
        self.close(done, &mut open, &mut keyed_top, &mut marks, &mut short, had);
        continue;
      }
      if self.moves(all) {
        return None;
      }
      let tag = &all[1..1 + all[1..].find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')?];
      roots += (open.len() == 1) as usize;
      let on = open.last_mut()?;
      let key = match self.id.of(all) {
        Some(k) => (!k.is_empty()).then_some((true, k)),
        None => self.key.of(all).filter(|k| !k.is_empty()).map(|k| (false, k)),
      };
      let path = match key {
        Some((_, k)) => self.by.mix(on.path, k),
        None => {
          on.nodes = self.by.mix(on.nodes, tag);
          self.by.mix(on.path ^ on.nodes, "")
        }
      };
      let keyed = key.map(|(is_id, k)| {
        tell(&mut open, keyed_top, from);
        let prev = keyed_top;
        keyed_top = Some(open.len());
        KeyedOpen { hasher: self.by.build_hasher(), is_id, key: k, prev }
      });
      open.push(Open { tag, from: short.len(), path, nodes: 0, keyed });
      said(&mut short, all);
      if VOID.contains(&tag) || all.ends_with("/>") {
        if key.is_some() {
          tell(&mut open, keyed_top, to);
        }
        let done = open.pop()?;
        self.close(done, &mut open, &mut keyed_top, &mut marks, &mut short, had);
      }
    }
    let &(root, whole) = marks.last()?;
    let root_end = tag_end(html)?;
    let root_head = &html[..root_end];
    let root_id = self.id.of(root_head)?;
    if open.len() != 1 || roots != 1 || root != self.by.mix(0, root_id) {
      return None;
    }
    let root_tag =
      &root_head[1..1 + root_head[1..].find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/').unwrap_or(root_head.len() - 1)];
    let root_same = if html.len() >= SPARE + root_id.len() + 2 * root_tag.len() && whole != 0 {
      let mut s = String::with_capacity(20 + root_id.len() + 2 * root_tag.len());
      s.push('<');
      s.push_str(root_tag);
      s.push_str(" id=\"");
      s.push_str(root_id);
      s.push_str("\" data-same>");
      if !VOID.contains(&root_tag) {
        s.push_str("</");
        s.push_str(root_tag);
        s.push('>');
      }
      Some(Arc::<str>::from(s))
    } else {
      None
    };
    marks.sort_unstable();
    for i in 1..marks.len() {
      if marks[i].0 == marks[i - 1].0 {
        (marks[i].1, marks[i - 1].1) = (0, 0)
      }
    }
    Some((Outline { whole, marks, root_same }, short))
  }

  fn close(
    &self,
    done: Open<'_>,
    open: &mut [Open<'_>],
    keyed_top: &mut Option<usize>,
    marks: &mut Vec<(u64, u64)>,
    short: &mut String,
    had: Option<&Outline>,
  ) {
    let Some(k) = done.keyed else { return };
    *keyed_top = k.prev;
    let is = k.hasher.finish();
    marks.push((done.path, is));
    if let Some(idx) = *keyed_top
      && let Some(parent) = open[idx].keyed.as_mut()
    {
      parent.hasher.write_u64(is);
    }
    if !had.is_some_and(|o| is != 0 && o.marks.binary_search_by_key(&done.path, |m| m.0).is_ok_and(|i| o.marks[i].1 == is)) {
      return;
    }
    if short.len() - done.from < SPARE + k.key.len() + 2 * done.tag.len() {
      return;
    }
    let name = if k.is_id { "id" } else { "data-key" };
    short.truncate(done.from);
    short.push('<');
    short.push_str(done.tag);
    short.push(' ');
    short.push_str(name);
    short.push_str("=\"");
    short.push_str(k.key);
    short.push_str("\" data-same>");
    if !VOID.contains(&done.tag) {
      short.push_str("</");
      short.push_str(done.tag);
      short.push('>');
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  fn held() -> Held {
    Held::new(1000, None)
  }
  fn sent(h: &Held, html: &str, had: Option<&str>) -> Option<Sent> {
    h.send(&Drawn::new(html), had, false)
  }
  fn page(rows: &[(&str, &str)], before: &str) -> String {
    let long = "x".repeat(120);
    format!(
      "<main id=\"main\">{before}<div><ul>{}</ul></div><p>{}</p></main>",
      rows.iter().map(|(k, v)| format!("<li data-key=\"{k}\"><b>{long}</b>{v}</li>")).collect::<String>(),
      "y".repeat(1000)
    )
  }
  fn turn(h: &Held, a: &str, b: &str) -> String {
    let was = sent(h, a, None).unwrap();
    assert!(was.short.is_none());
    sent(h, b, Some(&was.is)).unwrap().short.unwrap().to_string()
  }

  #[test]
  fn an_answer_leaves_out_what_the_page_holds() {
    let h = held();
    let said = turn(&h, &page(&[("a", "1"), ("b", "2")], ""), &page(&[("a", "1"), ("b", "3")], ""));
    assert!(said.contains("<li data-key=\"a\" data-same></li>"), "{said}");
    assert!(said.contains("</b>3</li>") && !said.contains("data-key=\"b\" data-same"), "{said}");
    let a = page(&[("a", "1")], "");
    assert_eq!(turn(&h, &a, &a), "<main id=\"main\" data-same></main>");
  }
  #[test]
  fn a_row_is_sent_whole_where_the_browser_could_not_tell_its_list() {
    let said = turn(&held(), &page(&[("a", "1")], ""), &page(&[("a", "1")], "<div>new</div>"));
    assert!(!said.contains("data-same"), "{said}");
    let said = turn(&held(), &page(&[("a", "1")], ""), &page(&[("a", "1")], "<div data-key=\"new\">new</div>"));
    assert!(said.contains("data-key=\"a\" data-same"), "a keyed element does not move the ones after it: {said}");
  }
  #[test]
  fn an_unknown_or_forgotten_page_gets_everything() {
    let (h, a) = (Held::new(4, None), page(&[("a", "1")], ""));
    let was = sent(&h, &a, None).unwrap();
    assert!(sent(&h, &a, Some("beef")).unwrap().short.is_none());
    for i in 0..4 {
      sent(&h, &page(&[("a", &i.to_string()), ("b", "")], ""), None);
    }
    assert!(sent(&h, &a, Some(&was.is)).unwrap().short.is_none());
  }
  #[test]
  fn what_changes_by_itself_is_never_held() {
    assert!(sent(&held(), &page(&[("a", "<i data-stream=\"/x\"></i>")], ""), None).is_none());
  }
  #[test]
  fn two_rows_with_one_key_are_never_left_out() {
    let two = |v| page(&[("a", "1"), ("a", v)], "");
    assert!(!turn(&held(), &two("2"), &two("3")).contains("data-same"));
  }
  #[test]
  fn multiline_opening_tags_still_outline() {
    let a = page(&[("a", "1")], "<div\n  class=\"note\">hi</div>");
    let b = page(&[("a", "1")], "<div\n  class=\"note\">hi</div>");
    assert_eq!(turn(&held(), &a, &b), "<main id=\"main\" data-same></main>");
  }
}
