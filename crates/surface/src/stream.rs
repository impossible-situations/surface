use crate::http::{Ask, takes};
use axum::{
    body::{Body, Bytes},
    http::{HeaderName, HeaderValue, header},
    response::{IntoResponse, Response},
};
use flate2::{Compression, write::DeflateEncoder};
use futures_util::stream::unfold;
use std::{convert::Infallible, io::Write, time::Duration};
use tokio::time::Instant;

pub(crate) const QUIET: Duration = Duration::from_secs(20);
const LASTS: Duration = Duration::from_secs(600);

pub(crate) const STILL_HERE: &str = ":\n\n";
pub(crate) fn event(html: &str) -> String {
    format!("data: {}\n\n", html.replace('\r', "").replace('\n', "\ndata: "))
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
    let body = Body::from_stream(unfold((speaker, pack), |(mut speaker, mut pack)| async move {
        let said = speaker.next().await?;
        let bytes = match &mut pack {
            Some(p) => p.pack(&said, speaker.rests()),
            None => said.into(),
        };
        Some((Ok::<_, Infallible>(bytes), (speaker, pack)))
    }));
    let mut r = (
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-store"),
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
    now: Option<DeflateEncoder<Vec<u8>>>,
}
impl Pack {
    fn pack(&mut self, said: &str, rests: bool) -> Bytes {
        let z = self.now.get_or_insert_with(|| DeflateEncoder::new(Vec::new(), Compression::fast()));
        if !std::mem::replace(&mut self.begun, true) {
            z.get_mut().extend([0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255])
        }
        z.write_all(said.as_bytes()).and_then(|_| z.flush()).expect("writing to memory");
        let bytes = std::mem::take(z.get_mut()).into();
        if rests {
            self.now = None
        }
        bytes
    }
}
