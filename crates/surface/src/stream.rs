use crate::http::{Ask, takes};
use axum::{
  body::{Body, Bytes},
  http::{HeaderName, HeaderValue, header},
  response::{IntoResponse, Response},
};
use flate2::{Compression, Crc, write::DeflateEncoder};
use futures_util::stream::unfold;
use std::{convert::Infallible, io::Write, time::Duration};
use tokio::time::Instant;

pub(crate) const QUIET: Duration = Duration::from_secs(20);
const LASTS: Duration = Duration::from_secs(600);

pub(crate) const STILL_HERE: &str = ":\n\n";
const GZIP_HEAD: [u8; 10] = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
const STILL_PACKED: [u8; 8] = [0x00, 0x03, 0x00, 0xfc, 0xff, b':', b'\n', b'\n'];
const STILL_FIRST: [u8; 18] = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255, 0x00, 0x03, 0x00, 0xfc, 0xff, b':', b'\n', b'\n'];

pub(crate) fn event(html: &str) -> String {
  let mut out = String::with_capacity(html.len() + 16);
  out.push_str("data: ");
  let bytes = html.as_bytes();
  let mut start = 0;
  while let Some(rel) = memchr::memchr2(b'\r', b'\n', &bytes[start..]) {
    let i = start + rel;
    out.push_str(&html[start..i]);
    if bytes[i] == b'\n' {
      out.push_str("\ndata: ");
    }
    start = i + 1;
  }
  out.push_str(&html[start..]);
  out.push_str("\n\n");
  out
}
pub(crate) fn hello(ask: &Ask) -> String {
  format!("event: build\ndata: {}\n\n", ask.build())
}
pub(crate) fn ends(ask: &Ask) -> Instant {
  Instant::now() + LASTS + Duration::from_millis(ask.reader.now.0.unsigned_abs() % 60 * 1000)
}

pub(crate) trait Speaker: Send + 'static {
  fn next(&mut self) -> impl Future<Output = Option<String>> + Send;
  fn rests(&self) -> bool;
}

pub(crate) fn stream(ask: &Ask, speaker: impl Speaker) -> Response {
  let small = takes(&ask.headers, "gzip");
  let pack = small.then(Pack::default);
  let body = Body::from_stream(unfold((speaker, pack, false), |(mut speaker, mut pack, done)| async move {
    if done {
      return None;
    }
    match speaker.next().await {
      Some(said) => {
        let bytes = match &mut pack {
          Some(p) => p.pack(&said, speaker.rests()),
          None => said.into(),
        };
        Some((Ok::<_, Infallible>(bytes), (speaker, pack, false)))
      }
      None => {
        let tail = pack.as_mut().and_then(Pack::finish)?;
        Some((Ok::<_, Infallible>(tail), (speaker, pack, true)))
      }
    }
  }));
  let mut r = (
    [
      (header::CONTENT_TYPE, "text/event-stream"),
      (header::CACHE_CONTROL, "no-store"),
      (header::VARY, "accept-encoding"),
      (HeaderName::from_static("x-accel-buffering"), "no"),
    ],
    body,
  )
    .into_response();
  if small {
    r.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
  }
  r
}

#[derive(Default)]
struct Pack {
  begun: bool,
  crc: Crc,
  now: Option<Box<DeflateEncoder<Vec<u8>>>>,
}
impl Pack {
  fn pack(&mut self, said: &str, rests: bool) -> Bytes {
    if self.now.is_none() && said == STILL_HERE {
      self.crc.update(STILL_HERE.as_bytes());
      return if std::mem::replace(&mut self.begun, true) { Bytes::from_static(&STILL_PACKED) } else { Bytes::from_static(&STILL_FIRST) };
    }
    if self.now.is_none() && rests && said.len() <= 256 {
      let raw = said.as_bytes();
      let len = raw.len() as u16;
      let first = !std::mem::replace(&mut self.begun, true);
      let mut out = Vec::with_capacity((if first { GZIP_HEAD.len() } else { 0 }) + 5 + raw.len());
      if first {
        out.extend_from_slice(&GZIP_HEAD);
      }
      out.push(0x00);
      out.extend_from_slice(&len.to_le_bytes());
      out.extend_from_slice(&(!len).to_le_bytes());
      out.extend_from_slice(raw);
      self.crc.update(raw);
      return out.into();
    }
    let z = self.now.get_or_insert_with(|| Box::new(DeflateEncoder::new(Vec::new(), Compression::fast())));
    if !std::mem::replace(&mut self.begun, true) {
      z.get_mut().extend(GZIP_HEAD)
    }
    self.crc.update(said.as_bytes());
    z.write_all(said.as_bytes()).and_then(|_| z.flush()).expect("writing to memory");
    let bytes = std::mem::take(z.get_mut()).into();
    if rests {
      self.now = None
    }
    bytes
  }
  fn finish(&mut self) -> Option<Bytes> {
    if !self.begun {
      return None;
    }
    let mut bytes = match self.now.take() {
      Some(z) => z.finish().expect("writing to memory"),
      None => vec![0x03, 0x00],
    };
    bytes.extend_from_slice(&self.crc.sum().to_le_bytes());
    bytes.extend_from_slice(&self.crc.amount().to_le_bytes());
    Some(bytes.into())
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use flate2::read::GzDecoder;
  use std::io::Read;

  fn gunzip(chunks: &[Bytes]) -> String {
    let raw: Vec<u8> = chunks.iter().flat_map(|c| c.iter().copied()).collect();
    let mut out = String::new();
    GzDecoder::new(&raw[..]).read_to_string(&mut out).unwrap();
    out
  }

  #[test]
  fn idle_heartbeats_decompress_cleanly_between_events() {
    let mut p = Pack::default();
    let mut chunks = vec![
      p.pack("event: build\ndata: v1\n\n", true),
      p.pack(STILL_HERE, true),
      p.pack(STILL_HERE, true),
      p.pack(&event("<p>a\r\nb\nc</p>"), false),
      p.pack(STILL_HERE, true),
      p.pack(STILL_HERE, true),
    ];
    assert_eq!(chunks[1].as_ref(), &STILL_PACKED);
    assert_eq!(chunks[5].as_ref(), &STILL_PACKED);
    chunks.push(p.finish().unwrap());
    assert_eq!(gunzip(&chunks), "event: build\ndata: v1\n\n:\n\n:\n\ndata: <p>a\ndata: b\ndata: c</p>\n\n:\n\n:\n\n");

    let mut first_idle = Pack::default();
    let chunks = [first_idle.pack(STILL_HERE, true), first_idle.pack("data: ok\n\n", true), first_idle.finish().unwrap()];
    assert_eq!(chunks[0].as_ref(), &STILL_FIRST);
    assert_eq!(gunzip(&chunks), ":\n\ndata: ok\n\n");
  }
}
