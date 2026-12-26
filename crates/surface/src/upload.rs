use axum::{
  body::{BodyDataStream, Bytes},
  extract::{FromRequest, Request},
  http::{StatusCode, header},
  response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use std::{fmt, time::Duration};
use tokio::time::Instant;

pub struct Upload {
  body: BodyDataStream,
  held: Vec<u8>,
  mark: Vec<u8>,
  left: usize,
  deadline: Instant,
  place: State,
}
#[derive(PartialEq)]
enum State {
  Start,
  Inside,
  Between,
  Over,
  Failed(UploadError),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Field {
  pub name: String,
  pub file: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum UploadError {
  TooLarge,
  Broken,
  Slow,
}
impl fmt::Display for UploadError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      UploadError::TooLarge => "upload exceeds the size limit",
      UploadError::Broken => "upload stream ended or was malformed",
      UploadError::Slow => "upload timed out waiting for data",
    })
  }
}
impl std::error::Error for UploadError {}
impl IntoResponse for UploadError {
  fn into_response(self) -> Response {
    match self {
      UploadError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
      UploadError::Broken => StatusCode::BAD_REQUEST,
      UploadError::Slow => StatusCode::REQUEST_TIMEOUT,
    }
    .into_response()
  }
}

const HEAD: usize = 8 * 1024;
const TEXT: usize = 256 * 1024;
const QUIET: Duration = Duration::from_secs(30);
const MOST: usize = 10 * 1024 * 1024;

fn find(all: &[u8], what: &[u8]) -> Option<usize> {
  memchr::memmem::find(all, what)
}

fn clean_file(raw: String) -> Option<String> {
  let clean: String = raw.chars().filter(|c| !c.is_ascii_control()).collect();
  let base = clean.rsplit(['/', '\\']).next().unwrap_or("");
  (!matches!(base, "" | "." | "..")).then(|| base.to_string())
}

impl<S: Send + Sync> FromRequest<S> for Upload {
  type Rejection = StatusCode;
  async fn from_request(r: Request, _: &S) -> Result<Upload, StatusCode> {
    let kind = r
      .headers()
      .get(header::CONTENT_TYPE)
      .and_then(|h| h.to_str().ok())
      .filter(|k| k.to_ascii_lowercase().starts_with("multipart/form-data"))
      .ok_or(StatusCode::UNSUPPORTED_MEDIA_TYPE)?;
    let mark = kind
      .split(';')
      .find_map(|p| {
        let p = p.trim();
        let (k, v) = p.split_once('=')?;
        k.trim().eq_ignore_ascii_case("boundary").then(|| v.trim().trim_matches('"'))
      })
      .filter(|b| !b.is_empty() && b.len() <= 70)
      .ok_or(StatusCode::BAD_REQUEST)?;
    Ok(Upload {
      mark: format!("\r\n--{mark}").into_bytes(),
      body: r.into_body().into_data_stream(),
      held: b"\r\n".to_vec(),
      left: MOST,
      deadline: Instant::now() + QUIET * 10,
      place: State::Start,
    })
  }
}

impl Upload {
  pub fn max_bytes(mut self, bytes: usize) -> Upload {
    self.left = bytes;
    self
  }

  async fn more(&mut self) -> Result<(), UploadError> {
    if let State::Failed(e) = self.place {
      return Err(e);
    }
    let remaining = self.deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
      self.place = State::Failed(UploadError::Slow);
      return Err(UploadError::Slow);
    }
    let next = tokio::time::timeout(QUIET.min(remaining), self.body.next()).await.map_err(|_| {
      self.place = State::Failed(UploadError::Slow);
      UploadError::Slow
    })?;
    let b = next.ok_or(UploadError::Broken).and_then(|r| r.map_err(|_| UploadError::Broken)).inspect_err(|&e| {
      self.place = State::Failed(e);
    })?;
    let Some(left) = self.left.checked_sub(b.len()) else {
      self.place = State::Failed(UploadError::TooLarge);
      return Err(UploadError::TooLarge);
    };
    self.left = left;
    self.held.extend_from_slice(&b);
    Ok(())
  }

  fn find_boundary(&self) -> Option<usize> {
    let mut from = 0;
    while let Some(rel) = find(&self.held[from..], &self.mark) {
      let at = from + rel;
      let after = at + self.mark.len();
      if self.held.len() < after + 2 {
        return None;
      }
      if matches!(&self.held[after..after + 2], b"\r\n" | b"--") {
        return Some(at);
      }
      from = at + 1;
    }
    None
  }

  pub async fn next(&mut self) -> Result<Option<Field>, UploadError> {
    if let State::Failed(e) = self.place {
      return Err(e);
    }
    while self.place == State::Inside {
      self.chunk().await?;
    }
    if self.place == State::Start {
      let at = loop {
        if let Some(i) = self.find_boundary() {
          break i + self.mark.len();
        }
        if self.held.len() > HEAD {
          self.place = State::Failed(UploadError::Broken);
          return Err(UploadError::Broken);
        }
        self.more().await?
      };
      self.held.drain(..at);
      self.place = State::Between;
    }
    if self.place == State::Over {
      return Ok(None);
    }
    while self.held.len() < 2 {
      self.more().await?
    }
    if self.held.starts_with(b"--") {
      self.place = State::Over;
      return Ok(None);
    }
    let end = loop {
      if let Some(i) = find(&self.held, b"\r\n\r\n") {
        break i;
      }
      if self.held.len() > HEAD {
        self.place = State::Failed(UploadError::Broken);
        return Err(UploadError::Broken);
      }
      self.more().await?;
    };
    let head = String::from_utf8_lossy(&self.held[..end]).into_owned();
    self.held.drain(..end + 4);
    let broken = |place: &mut State| {
      *place = State::Failed(UploadError::Broken);
      UploadError::Broken
    };
    let says = head.lines().find(|l| l.to_ascii_lowercase().starts_with("content-disposition:")).ok_or_else(|| broken(&mut self.place))?;
    let value = |n: &str| {
      let mut rest = says.split_once(':')?.1.split_once(';')?.1;
      while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() {
          break;
        }
        let Some((k, v)) = rest.split_once('=') else { break };
        if let Some((before, _)) = k.split_once(';') {
          rest = &rest[before.len() + 1..];
          continue;
        }
        let v = v.trim_start();
        let (val, tail) = if let Some(quoted) = v.strip_prefix('"') {
          let (val, after) = quoted.split_once('"')?;
          let tail = after.split_once(';').map_or("", |(_, tail)| tail);
          (val, tail)
        } else {
          match v.split_once(';') {
            Some((val, tail)) => (val.trim_end(), tail),
            None => (v.trim_end(), ""),
          }
        };
        if k.trim().eq_ignore_ascii_case(n) {
          return Some(val.replace("%22", "\"").replace("%0D", "\r").replace("%0d", "\r").replace("%0A", "\n").replace("%0a", "\n"));
        }
        rest = tail;
      }
      None
    };
    let name = value("name").ok_or_else(|| broken(&mut self.place))?;
    let file = value("filename").and_then(clean_file);
    self.place = State::Inside;
    Ok(Some(Field { name, file }))
  }

  pub async fn chunk(&mut self) -> Result<Option<Bytes>, UploadError> {
    if let State::Failed(e) = self.place {
      return Err(e);
    }
    if self.place != State::Inside {
      return Ok(None);
    }
    loop {
      if let Some(i) = self.find_boundary() {
        let b = Bytes::copy_from_slice(&self.held[..i]);
        self.held.drain(..i + self.mark.len());
        self.place = State::Between;
        return Ok(Some(b).filter(|b| !b.is_empty()));
      }
      let keep = self.mark.len() + 1;
      let sure = self.held.len().saturating_sub(keep);
      if sure > 0 {
        return Ok(Some(self.held.drain(..sure).collect::<Vec<_>>().into()));
      }
      self.more().await?;
    }
  }

  pub async fn text(&mut self) -> Result<String, UploadError> {
    let mut all = vec![];
    while let Some(b) = self.chunk().await? {
      all.extend_from_slice(&b);
      if all.len() > TEXT {
        return Err(UploadError::TooLarge);
      }
    }
    String::from_utf8(all).map_err(|_| UploadError::Broken)
  }

  pub async fn dismiss(mut self) {
    self.place = State::Inside;
    self.left = 4 * MOST;
    let _ = tokio::time::timeout(QUIET, async {
      loop {
        self.held.clear();
        if self.more().await.is_err() {
          return;
        }
      }
    })
    .await;
  }
}

pub fn detect_mime(start: &[u8]) -> Option<&'static str> {
  let kinds: [(&[u8], &str); 5] = [
    (b"%PDF-", "application/pdf"),
    (b"\xff\xd8\xff", "image/jpeg"),
    (b"\x89PNG\r\n\x1a\n", "image/png"),
    (b"GIF8", "image/gif"),
    (b"PK\x03\x04", "application/zip"),
  ];
  if start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP") {
    return Some("image/webp");
  }
  if start.get(4..8) == Some(b"ftyp") && start.get(8..12).is_some_and(|b| [&b"heic"[..], b"heix", b"mif1"].contains(&b)) {
    return Some("image/heic");
  }
  kinds.iter().find(|k| start.starts_with(k.0)).map(|k| k.1)
}

#[cfg(test)]
mod tests {
  use super::*;
  use axum::body::Body;

  async fn form(body: &[u8], size: usize) -> Upload {
    let pieces: Vec<Result<Vec<u8>, std::io::Error>> = body.chunks(size).map(|c| Ok(c.to_vec())).collect();
    let r = Request::builder()
      .header("content-type", "multipart/form-data; boundary=XyZ")
      .body(Body::from_stream(futures_util::stream::iter(pieces)))
      .unwrap();
    Upload::from_request(r, &()).await.unwrap()
  }
  const SENT: &[u8] = b"--XyZ\r\nContent-Disposition: form-data; name=\"words\"\r\n\r\nh\xc3\xa9llo\r\n--XyZ\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a %22b%22.pdf\"\r\nContent-Type: application/pdf\r\n\r\n%PDF-\r\n--Xy\r\n\r\n--XyZ\r\nContent-Disposition: form-data; name=\"none\"; filename=\"\"\r\n\r\n\r\n--XyZ--\r\n";

  #[tokio::test]
  async fn a_form_reads_the_same_however_it_is_cut_up() {
    for size in 1..SENT.len() + 1 {
      let mut u = form(SENT, size).await;
      assert_eq!(u.next().await, Ok(Some(Field { name: "words".into(), file: None })));
      assert_eq!(u.text().await.as_deref(), Ok("héllo"));
      assert_eq!(u.next().await, Ok(Some(Field { name: "file".into(), file: Some("a \"b\".pdf".into()) })));
      let mut all = vec![];
      while let Some(b) = u.chunk().await.unwrap() {
        all.extend_from_slice(&b)
      }
      assert_eq!(all, b"%PDF-\r\n--Xy\r\n", "in pieces of {size}");
      assert_eq!(u.next().await.unwrap().unwrap().file, None);
      assert_eq!((u.next().await, u.next().await), (Ok(None), Ok(None)));
    }
  }
  #[tokio::test]
  async fn too_much_and_cut_short_are_told_apart() {
    async fn all(mut u: Upload) -> Result<(), UploadError> {
      while u.next().await?.is_some() {}
      Ok(())
    }
    assert_eq!(all(form(SENT, 16).await).await, Ok(()));
    assert_eq!(all(form(SENT, 16).await.max_bytes(100)).await, Err(UploadError::TooLarge));
    assert_eq!(all(form(&SENT[..200], 16).await).await, Err(UploadError::Broken));
    assert_eq!(all(form(&vec![b'x'; 20_000], 512).await).await, Err(UploadError::Broken));
  }
  #[test]
  fn a_file_is_known_by_what_it_holds() {
    assert_eq!(
      [detect_mime(b"%PDF-1.7"), detect_mime(b"\0\0\0\x18ftypheic"), detect_mime(b"<script>")],
      [Some("application/pdf"), Some("image/heic"), None]
    );
  }
  #[tokio::test]
  async fn unquoted_parameters_do_not_skip_later_ones() {
    let body = b"--XyZ\r\nContent-Disposition: form-data; name=file; filename=\"a.pdf\"\r\n\r\n%PDF-\r\n--XyZ--\r\n";
    let mut u = form(body, 7).await;
    assert_eq!(u.next().await, Ok(Some(Field { name: "file".into(), file: Some("a.pdf".into()) })));
    assert_eq!(u.text().await.as_deref(), Ok("%PDF-"));
    assert_eq!(u.next().await, Ok(None));
  }
  #[tokio::test]
  async fn malformed_part_headers_leave_the_upload_failed() {
    for body in [
      &b"--XyZ\r\nContent-Type: text/plain\r\n\r\nhi\r\n--XyZ--\r\n"[..],
      &b"--XyZ\r\nContent-Disposition: form-data; filename=\"a.pdf\"\r\n\r\nhi\r\n--XyZ--\r\n"[..],
    ] {
      let mut u = form(body, 16).await;
      assert_eq!(u.next().await, Err(UploadError::Broken));
      assert_eq!(u.chunk().await, Err(UploadError::Broken));
      assert_eq!(u.next().await, Err(UploadError::Broken));
    }
  }
  #[tokio::test]
  async fn uploaded_filenames_are_sanitized_to_safe_basenames() {
    for (raw, want) in [
      ("../../etc/passwd", Some("passwd")),
      ("C:\\Users\\a\\doc.pdf", Some("doc.pdf")),
      ("dir/a%0D%0Ab\0.txt", Some("ab.txt")),
      (".", None),
      ("..", None),
      ("../..", None),
      ("dir/", None),
      (".\0.", None),
    ] {
      let body = format!("--XyZ\r\nContent-Disposition: form-data; name=\"f\"; filename=\"{raw}\"\r\n\r\nx\r\n--XyZ--\r\n");
      let mut u = form(body.as_bytes(), 16).await;
      assert_eq!(u.next().await.unwrap().unwrap().file.as_deref(), want, "{raw}");
    }
  }
  #[tokio::test(start_paused = true)]
  async fn slow_drip_uploads_hit_the_total_deadline() {
    let stream = futures_util::stream::unfold(0u32, |n| async move {
      tokio::time::sleep(Duration::from_secs(20)).await;
      let bytes = if n == 0 { b"--XyZ\r\nContent-Disposition: form-data; name=\"f\"\r\n\r\n".to_vec() } else { b"x".to_vec() };
      Some((Ok::<_, std::io::Error>(bytes), n + 1))
    });
    let r = Request::builder().header("content-type", "multipart/form-data; boundary=XyZ").body(Body::from_stream(stream)).unwrap();
    let mut u = Upload::from_request(r, &()).await.unwrap();
    assert!(u.next().await.is_ok());
    let mut result = Ok(());
    loop {
      match u.chunk().await {
        Ok(Some(_)) => {}
        Ok(None) => break,
        Err(e) => {
          result = Err(e);
          break;
        }
      }
    }
    assert_eq!(result, Err(UploadError::Slow));
  }
}
