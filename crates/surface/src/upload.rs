use axum::{
    body::{BodyDataStream, Bytes},
    extract::{FromRequest, Request},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use std::time::Duration;

/// A form with files, read as it arrives. Only what has not been handed over yet is held, so a file can be larger than memory.
pub struct Upload {
    body: BodyDataStream,
    held: Vec<u8>,
    mark: Vec<u8>,
    left: usize,
    place: Place,
}
#[derive(PartialEq)]
enum Place {
    Start,
    Inside,
    Between,
    Over,
}

/// One field of the form. `file` is the name the person's computer gave it, which is only fit to be shown.
#[derive(Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub file: Option<String>,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Spoiled {
    TooLarge,
    Broken,
    Slow,
}
impl IntoResponse for Spoiled {
    fn into_response(self) -> Response {
        match self {
            Spoiled::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Spoiled::Broken => StatusCode::BAD_REQUEST,
            Spoiled::Slow => StatusCode::REQUEST_TIMEOUT,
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
            .find_map(|p| p.trim().strip_prefix("boundary="))
            .map(|b| b.trim_matches('"'))
            .filter(|b| !b.is_empty() && b.len() <= 70)
            .ok_or(StatusCode::BAD_REQUEST)?;
        Ok(Upload {
            mark: format!("\r\n--{mark}").into_bytes(),
            body: r.into_body().into_data_stream(),
            held: b"\r\n".to_vec(),
            left: MOST,
            place: Place::Start,
        })
    }
}

impl Upload {
    /// How much the whole form may be, in bytes. It is 10 MB unless this says otherwise.
    pub fn most(mut self, bytes: usize) -> Upload {
        self.left = bytes;
        self
    }

    async fn more(&mut self) -> Result<(), Spoiled> {
        let next = tokio::time::timeout(QUIET, self.body.next()).await.map_err(|_| Spoiled::Slow)?;
        let b = next.ok_or(Spoiled::Broken)?.map_err(|_| Spoiled::Broken)?;
        self.left = self.left.checked_sub(b.len()).ok_or(Spoiled::TooLarge)?;
        self.held.extend_from_slice(&b);
        Ok(())
    }

    /// The next field. Whatever was not read of the last one is passed over.
    pub async fn next(&mut self) -> Result<Option<Part>, Spoiled> {
        while self.place == Place::Inside {
            self.chunk().await?;
        }
        if self.place == Place::Start {
            while find(&self.held, &self.mark).is_none() {
                if self.held.len() > HEAD {
                    return Err(Spoiled::Broken);
                }
                self.more().await?
            }
            let at = find(&self.held, &self.mark).unwrap() + self.mark.len();
            self.held.drain(..at);
            self.place = Place::Between;
        }
        if self.place == Place::Over {
            return Ok(None);
        }
        while self.held.len() < 2 {
            self.more().await?
        }
        if self.held.starts_with(b"--") {
            self.place = Place::Over;
            return Ok(None);
        }
        let end = loop {
            if let Some(i) = find(&self.held, b"\r\n\r\n") {
                break i;
            }
            if self.held.len() > HEAD {
                return Err(Spoiled::Broken);
            }
            self.more().await?;
        };
        let head = String::from_utf8_lossy(&self.held[..end]).into_owned();
        self.held.drain(..end + 4);
        self.place = Place::Inside;
        let says = head.lines().find(|l| l.to_ascii_lowercase().starts_with("content-disposition:")).ok_or(Spoiled::Broken)?;
        let value = |n: &str| {
            let from = says.find(&format!("; {n}=\""))? + n.len() + 4;
            Some(says[from..].split('"').next()?.replace("%22", "\"").replace("%0D", "\r").replace("%0A", "\n"))
        };
        Ok(Some(Part { name: value("name").ok_or(Spoiled::Broken)?, file: value("filename") }))
    }

    /// The next piece of the field being read, or nothing once it has ended.
    pub async fn chunk(&mut self) -> Result<Option<Bytes>, Spoiled> {
        if self.place != Place::Inside {
            return Ok(None);
        }
        loop {
            if let Some(i) = find(&self.held, &self.mark) {
                let b = Bytes::copy_from_slice(&self.held[..i]);
                self.held.drain(..i + self.mark.len());
                self.place = Place::Between;
                return Ok(Some(b).filter(|b| !b.is_empty()));
            }
            // The mark may have begun at the end of what is held.
            let sure = self.held.len().saturating_sub(self.mark.len() - 1);
            if sure > 0 {
                return Ok(Some(self.held.drain(..sure).collect::<Vec<_>>().into()));
            }
            self.more().await?;
        }
    }

    /// All of a field that is text.
    pub async fn text(&mut self) -> Result<String, Spoiled> {
        let mut all = vec![];
        while let Some(b) = self.chunk().await? {
            all.extend_from_slice(&b);
            if all.len() > TEXT {
                return Err(Spoiled::TooLarge);
            }
        }
        String::from_utf8(all).map_err(|_| Spoiled::Broken)
    }

    /// Hears out a form that has been refused. A browser that is cut off while it sends reports a lost connection, and never shows the answer.
    pub async fn dismiss(mut self) {
        self.left = 64 * MOST;
        loop {
            self.held.clear();
            if self.more().await.is_err() {
                return;
            }
        }
    }
}

/// What a file holds, by how it begins. The type and the name a browser sends are only what someone says it is.
pub fn looks_like(start: &[u8]) -> Option<&'static str> {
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
            assert_eq!(u.next().await, Ok(Some(Part { name: "words".into(), file: None })));
            assert_eq!(u.text().await.as_deref(), Ok("héllo"));
            assert_eq!(u.next().await, Ok(Some(Part { name: "file".into(), file: Some("a \"b\".pdf".into()) })));
            let mut all = vec![];
            while let Some(b) = u.chunk().await.unwrap() {
                all.extend_from_slice(&b)
            }
            assert_eq!(all, b"%PDF-\r\n--Xy\r\n", "in pieces of {size}");
            assert_eq!(u.next().await.unwrap().unwrap().file.as_deref(), Some(""));
            assert_eq!((u.next().await, u.next().await), (Ok(None), Ok(None)));
        }
    }
    #[tokio::test]
    async fn a_field_can_be_passed_over() {
        let mut u = form(SENT, 7).await;
        let mut names = vec![];
        while let Some(p) = u.next().await.unwrap() {
            names.push(p.name)
        }
        assert_eq!(names, ["words", "file", "none"]);
    }
    #[tokio::test]
    async fn too_much_and_cut_short_are_told_apart() {
        async fn all(mut u: Upload) -> Result<(), Spoiled> {
            while u.next().await?.is_some() {}
            Ok(())
        }
        assert_eq!(all(form(SENT, 16).await.most(100)).await, Err(Spoiled::TooLarge));
        assert_eq!(all(form(&SENT[..200], 16).await).await, Err(Spoiled::Broken));
        assert_eq!(all(form(&vec![b'x'; 20_000], 512).await).await, Err(Spoiled::Broken));
    }
    #[test]
    fn a_file_is_known_by_what_it_holds() {
        assert_eq!(
            [looks_like(b"%PDF-1.7"), looks_like(b"\0\0\0\x18ftypheic"), looks_like(b"<script>")],
            [Some("application/pdf"), Some("image/heic"), None]
        );
    }
}
