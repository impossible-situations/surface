mod ask;
mod assets;
mod document;
mod format;
mod guard;
mod news;
mod patch;
mod shown;

pub(crate) use assets::files;
pub use {
  ask::{Ask, defer},
  document::Document,
  patch::{At, Patch},
};
pub(crate) use {document::seal, guard::headers, news::News, patch::print};

use crate::{
  Config, Page, Places, Settings, ViewModel,
  changes::{Changes, Cursor},
  held::Held,
  live,
  reads::{Counts, Reads},
  release::{Compiled, Release},
  serve::Window,
  sites::Framing,
  store::{Folder, Store},
};
use axum::{
  Router,
  body::{Body, Bytes},
  extract::{FromRequest, Request, State},
  http::{
    HeaderMap, HeaderName, HeaderValue, StatusCode,
    header::{self, AsHeaderName},
  },
  middleware,
  response::{IntoResponse, Response},
  routing::{Route, get},
};
use format::Format;
use serde::de::DeserializeOwned;
use shown::Shown;
use std::{
  borrow::Cow,
  collections::{BTreeMap, HashMap},
  convert::Infallible,
  fmt::Display,
  path::{Path, PathBuf},
  pin::Pin,
  sync::{
    Arc, Mutex, OnceLock, RwLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
  },
};
use surface_view::{Data, Model, Moment, Ty, View, form, ir::Plan, reader::Reader, render};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use tower::{Layer, Service, ServiceExt};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) const BUILD: HeaderName = HeaderName::from_static("surface-build");
const OUTLINES: usize = 2_000_000;
const SHARED: &str = "public, max-age=60";
const OWN: &str = "private, no-cache";
const ALIVE: &str = concat!(r#"{"status":"alive","surface":""#, env!("CARGO_PKG_VERSION"), r#""}"#);
const READY: &str = concat!(r#"{"status":"ready","surface":""#, env!("CARGO_PKG_VERSION"), r#""}"#);
const DRAINING: &str = concat!(r#"{"status":"draining","surface":""#, env!("CARGO_PKG_VERSION"), r#""}"#);

pub(super) struct KindHead {
  pub(super) map_script: String,
  pub(super) map_hash: String,
  pub(super) loader_script: String,
}

pub(crate) struct Now {
  pub(super) id: u64,
  pub release: Release,
  pub plans: HashMap<String, Plan>,
  pub texts: HashMap<String, Plan>,
  letters: BTreeMap<String, String>,
  maps: HashMap<String, KindHead>,
  pub(super) assets: HashMap<String, Bytes>,
  pub(super) build_header: HeaderValue,
  pub(super) app_css_href: String,
  pub(super) face_preload: String,
  pub(super) favicon_link: String,
  pub(super) dev_script: String,
}
fn loader(kind: &str) -> String {
  if kind.is_empty() { "core".into() } else { format!("core.{kind}") }
}
fn plan<'a>(plans: &'a HashMap<String, Plan>, name: &str) -> &'a Plan {
  plans.get(name).unwrap_or_else(|| panic!("add {name} to the app's pages"))
}
impl Now {
  fn view<T: Data + ?Sized>(&self, name: &str, model: &T, reader: &Reader) -> View {
    render::draw(plan(&self.plans, name), model, reader)
  }
  fn views<T: Data>(&self, name: &str, items: impl IntoIterator<Item = T>, reader: &Reader) -> View {
    render::draw_many(plan(&self.plans, name), items, reader)
  }
}
struct Inner {
  id: u64,
  config: Config,
  build: PathBuf,
  store: Arc<dyn Store>,
  hosts: Vec<String>,
  initial_now: Arc<Now>,
  swapped: AtomicBool,
  now: RwLock<Arc<Now>>,
  news: Option<watch::Receiver<News>>,
  window: Window,
  draining: AtomicBool,
  stop: CancellationToken,
  held: Held,
  reads: Reads,
  routes: OnceLock<Router>,
  proofs: Option<Mutex<HashMap<String, String>>>,
  shown: Option<Shown>,
  at: String,
  among: bool,
  frame: Option<Framing>,
  leads: Vec<String>,
  #[cfg(feature = "tools")]
  parts: Vec<PathBuf>,
  remembers: Option<(String, String)>,
  mine_cookie: String,
  reader: Reader,
  lang: String,
}

#[derive(Clone)]
pub struct Surface(Arc<Inner>);

impl Now {
  pub(crate) fn new(release: Release, plans: Vec<Plan>, texts: Vec<Plan>, letters: BTreeMap<String, String>) -> Now {
    let kinds =
      release.files.keys().filter_map(|n| n.strip_prefix("core.")?.strip_suffix("js")).map(|k| k.trim_end_matches('.').to_string());
    let maps = kinds
      .map(|k| {
        let src = release.script(&loader(&k)).expect("just found");
        let mut imports = release.imports.clone();
        imports.insert("@surface/core".into(), src.clone());
        let map = serde_json::json!({"imports": imports}).to_string();
        let map_hash = seal(&map);
        let map_script = format!("<script type=\"importmap\">{map}</script>");
        let loader_script = format!("<script type=\"module\" src=\"{src}\"></script>");
        (k, KindHead { map_script, map_hash, loader_script })
      })
      .collect();
    let plans = plans
      .into_iter()
      .map(|p| {
        let p = p.placed(&|n| release.script(n));
        (p.name.clone(), p)
      })
      .collect();
    let texts = texts.into_iter().map(|p| (p.name.clone(), p)).collect();
    let build_header = HeaderValue::from_str(&release.id).unwrap_or_else(|_| HeaderValue::from_static(""));
    let app_css_href = release.files.get("app.css").map_or_else(String::new, |f| format!("/assets/{f}"));
    let face_preload = release
      .face
      .as_ref()
      .and_then(|f| release.files.get(f))
      .map_or_else(String::new, |f| format!("<link rel=\"preload\" href=\"/assets/{f}\" as=\"font\" type=\"font/woff2\" crossorigin>"));
    let favicon_link = release
      .files
      .get("favicon.svg")
      .map_or_else(String::new, |f| format!("<link rel=\"icon\" type=\"image/svg+xml\" href=\"/assets/{f}\">"));
    let dev_script =
      release.files.get("surface.dev.js").map_or_else(String::new, |f| format!("<script type=\"module\" src=\"/assets/{f}\"></script>"));
    Now {
      id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
      release,
      plans,
      texts,
      letters,
      maps,
      assets: HashMap::new(),
      build_header,
      app_css_href,
      face_preload,
      favicon_link,
      dev_script,
    }
  }
  pub(crate) fn load(&mut self, build: &Path) {
    let dir = build.join("assets");
    self.assets.clear();
    for f in self.release.files.values() {
      if let Ok(b) = std::fs::read(dir.join(f)) {
        self.assets.insert(f.clone(), Bytes::from(b));
      }
      let br = format!("{f}.br");
      if let Ok(b) = std::fs::read(dir.join(&br)) {
        self.assets.insert(br, Bytes::from(b));
      }
    }
  }
}

impl Surface {
  pub(crate) fn new(
    config: Config,
    p: &Places,
    settings: Settings,
    mut now: Now,
    news: Option<watch::Receiver<News>>,
    window: Window,
  ) -> Surface {
    now.load(&p.build);
    let changes = settings.changes.unwrap_or_else(Changes::unheard);
    changes.follow();
    let proofs = (cfg!(feature = "tools") && std::env::var_os("SURFACE_PROVE").is_some()).then(Mutex::default);
    let mine_cookie = format!("surface-mine{}", settings.at.replace('/', "-"));
    let reader = Reader::new(&config.reader.language, &config.reader.zone, None, Moment(0));
    let lang = escape(&config.reader.language).into_owned();
    let remembers = config.remembers.script().map(|(script, hash)| (format!("<script>{script}</script>"), format!(" 'sha256-{hash}'")));
    let now_arc = Arc::new(now);
    Surface(Arc::new(Inner {
      id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
      remembers,
      mine_cookie,
      reader,
      lang,
      shown: news.is_some().then(Shown::default),
      #[cfg(feature = "tools")]
      parts: config.themes.iter().map(|t| p.at(t)).collect(),
      at: settings.at,
      among: settings.among,
      frame: settings.frame,
      leads: settings.leads,
      reads: Reads::new(changes, settings.shelf),
      routes: OnceLock::new(),
      proofs,
      config,
      build: p.build.clone(),
      store: settings.store.unwrap_or_else(|| Arc::new(Folder(p.store.clone()))),
      hosts: settings.hosts,
      initial_now: now_arc.clone(),
      swapped: AtomicBool::new(false),
      now: RwLock::new(now_arc),
      news,
      window,
      draining: AtomicBool::new(false),
      stop: CancellationToken::new(),
      held: Held::new(OUTLINES, settings.key.as_deref()),
    }))
  }
  pub(crate) fn open(settings: Settings, places: &Places, pages: Vec<Page>) -> Result<Surface, String> {
    let b = Compiled::read(&places.build)?;
    b.fits(&pages)?;
    let window = Window::read(|n| std::env::var(n).ok())?;
    Ok(Surface::new(b.config, places, settings, Now::new(Release::read(&places.build)?, b.plans, b.texts, b.letters), None, window))
  }

  pub fn around(&self, pages: Router) -> Router {
    assert!(self.0.routes.set(pages.clone()).is_ok(), "around() takes all of an app's pages at once");
    let app = pages.merge(self.own()).layer(self.layer());
    if self.0.among { app } else { app.merge(files(vec![self.clone()])) }
  }
  pub(crate) fn visit<'a>(&'a self, ask: Ask) -> Pin<Box<dyn Future<Output = Response> + Send + 'a>> {
    Box::pin(async move {
      let Some(routes) = self.0.routes.get() else { return (StatusCode::INTERNAL_SERVER_ERROR, ask::BARE).into_response() };
      let mut r = Request::new(Body::empty());
      *r.uri_mut() = ask.path.parse().unwrap_or_default();
      *r.headers_mut() = (*ask.headers).clone();
      for h in [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::IF_NONE_MATCH] {
        r.headers_mut().remove(h);
      }
      r.extensions_mut().insert(ask.clone());
      ask::settled(routes.clone().oneshot(r).await.unwrap_or_else(|e| match e {}), &ask)
    })
  }
  pub(crate) async fn visit_patch(&self, ask: Ask) -> Result<(StatusCode, Option<String>, String), StatusCode> {
    let r = self.visit(ask).await;
    let status = r.status();
    if !r.headers().contains_key(BUILD) {
      return Err(status);
    }
    let kind = r.headers().get("surface-kind").and_then(|v| v.to_str().ok()).map(str::to_string);
    let Ok(b) = axum::body::to_bytes(r.into_body(), 16 << 20).await else {
      return Err(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let body = String::from_utf8(b.into()).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    Ok((status, kind, body))
  }
  pub(crate) fn reads(&self) -> &Reads {
    &self.0.reads
  }
  pub fn is(&self, other: &Surface) -> bool {
    Arc::ptr_eq(&self.0, &other.0)
  }
  pub fn counts(&self) -> &Counts {
    &self.0.reads.counts
  }
  pub(crate) fn proofs(&self) -> Option<&Mutex<HashMap<String, String>>> {
    self.0.proofs.as_ref()
  }
  fn own(&self) -> Router {
    let at = &self.0.at;
    let own = Router::new().route(&format!("{at}{}", live::AT), get(live::live));
    if self.0.news.is_some() { own.merge(news::routes(at)) } else { own }.with_state(self.clone())
  }
  pub(crate) fn layer(
    &self,
  ) -> impl Layer<
    Route,
    Service: Service<Request, Response: IntoResponse, Error: Into<Infallible>, Future: Send> + Clone + Send + Sync + 'static,
  > + Clone
  + Send
  + Sync
  + 'static {
    middleware::from_fn_with_state::<_, _, (State<Surface>, Request)>(self.clone(), guard::guard)
  }
  pub fn health(&self) -> Router {
    let s = self.clone();
    let ready = async move || {
      if s.draining() {
        (StatusCode::SERVICE_UNAVAILABLE, [(header::CONTENT_TYPE, "application/json")], DRAINING)
      } else {
        (StatusCode::OK, [(header::CONTENT_TYPE, "application/json")], READY)
      }
    };
    Router::new()
      .route("/healthz/alive", get(async || ([(header::CONTENT_TYPE, "application/json")], ALIVE)))
      .route("/healthz/ready", get(ready))
      .route_layer(middleware::from_fn_with_state(Arc::<[Surface]>::from([self.clone()]), guard::headers))
  }
  pub(crate) fn window(&self) -> Window {
    self.0.window
  }
  pub(crate) fn draining(&self) -> bool {
    self.0.draining.load(Ordering::Relaxed)
  }
  pub(crate) fn drain(&self) {
    self.0.draining.store(true, Ordering::Relaxed)
  }
  pub(crate) fn stop(&self) {
    self.0.stop.cancel()
  }
  #[cfg(feature = "tools")]
  pub(crate) fn is_stopped(&self) -> bool {
    self.0.stop.is_cancelled()
  }
  pub async fn stopped(&self) {
    self.0.stop.cancelled().await
  }

  #[cfg(feature = "tools")]
  pub(crate) fn swap(&self, mut n: Now) {
    n.load(&self.0.build);
    *self.0.now.write().unwrap() = Arc::new(n);
    self.0.swapped.store(true, Ordering::Release);
  }
  pub(crate) fn now(&self) -> Arc<Now> {
    if !self.0.swapped.load(Ordering::Acquire) {
      return self.0.initial_now.clone();
    }
    self.0.now.read().unwrap().clone()
  }

  pub fn view<T: Data + ?Sized>(&self, name: &str, model: &T, reader: &Reader) -> View {
    self.now().view(name, model, reader)
  }
  pub fn text<T: Data + ?Sized>(&self, name: &str, model: &T, reader: &Reader) -> String {
    render::render(plan(&self.now().texts, name), model, reader)
  }
  pub fn draw<T: ViewModel>(&self, model: &T, reader: &Reader) -> View {
    self.view(T::VIEW, model, reader)
  }
  pub(crate) fn letter_parts<T: ViewModel>(&self, model: &T, reader: &Reader) -> (String, String, Option<String>) {
    let n = self.now();
    let body = render::draw(plan(&n.plans, T::VIEW), model, reader).to_string();
    let css = n.letters.get(T::VIEW).unwrap_or_else(|| panic!("mark {} as a letter in the app's pages", T::VIEW)).clone();
    let text = n.texts.get(T::VIEW).map(|p| render::render(p, model, reader));
    (body, css, text)
  }
  pub fn files(&self) -> BTreeMap<String, String> {
    self.now().release.files.clone()
  }
  #[cfg(feature = "tools")]
  pub fn offer(&self) -> crate::theme::Offer {
    crate::theme::Offer { parts: self.0.parts.clone(), assets: self.files(), modules: crate::check::modules(&self.0.config) }
  }
  pub async fn changed(&self, topics: impl IntoIterator<Item = impl Display>) {
    let names: Vec<String> = topics.into_iter().map(|t| t.to_string()).collect();
    if !names.is_empty() {
      self.tell(&names).await;
    }
  }
  pub(super) async fn tell(&self, names: &[String]) -> Cursor {
    self.reads().changes.announce(names).await
  }
  pub fn anyone(&self) -> Reader {
    self.0.reader.later(Reader::now())
  }
}

pub fn cookie<'a>(h: &'a HeaderMap, name: &str) -> &'a str {
  h.get_all(header::COOKIE)
    .iter()
    .filter_map(|v| v.to_str().ok())
    .flat_map(|v| v.split(';'))
    .find_map(|c| c.trim().strip_prefix(name)?.strip_prefix('='))
    .unwrap_or("")
}
pub(crate) fn said(h: &HeaderMap, name: impl AsHeaderName) -> &str {
  h.get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
}
pub(crate) fn takes(h: &HeaderMap, coding: &str) -> bool {
  h.get_all(header::ACCEPT_ENCODING).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).any(|c| {
    let mut parts = c.split(';').map(str::trim);
    let Some(name) = parts.next() else { return false };
    if !name.eq_ignore_ascii_case(coding) {
      return false;
    }
    for p in parts {
      if let Some(q) = p.strip_prefix("q=").or_else(|| p.strip_prefix("Q="))
        && q.trim().parse::<f32>().is_ok_and(|n| n <= 0.0)
      {
        return false;
      }
    }
    true
  })
}
fn vary(shared: bool) -> &'static str {
  if shared { "accept" } else { "cookie" }
}
pub(crate) fn push_escaped(s: &str, out: &mut String) {
  let mut from = 0;
  for (i, b) in s.bytes().enumerate() {
    let to = match b {
      b'&' => "&amp;",
      b'<' => "&lt;",
      b'>' => "&gt;",
      b'"' => "&quot;",
      b'\'' => "&#39;",
      _ => continue,
    };
    out.push_str(&s[from..i]);
    out.push_str(to);
    from = i + 1;
  }
  out.push_str(&s[from..]);
}
pub fn escape(s: &str) -> Cow<'_, str> {
  let mut from = 0;
  let mut out = String::new();
  for (i, b) in s.bytes().enumerate() {
    let to = match b {
      b'&' => "&amp;",
      b'<' => "&lt;",
      b'>' => "&gt;",
      b'"' => "&quot;",
      b'\'' => "&#39;",
      _ => continue,
    };
    if out.is_empty() {
      out.reserve(s.len() + 8);
    }
    out.push_str(&s[from..i]);
    out.push_str(to);
    from = i + 1;
  }
  if from == 0 {
    return Cow::Borrowed(s);
  }
  out.push_str(&s[from..]);
  Cow::Owned(out)
}

pub struct Form<T>(pub T);

impl<S: Send + Sync, T: Model + DeserializeOwned> FromRequest<S> for Form<T> {
  type Rejection = StatusCode;
  async fn from_request(r: Request, state: &S) -> Result<Form<T>, StatusCode> {
    let bytes = Bytes::from_request(r, state).await.map_err(|_| StatusCode::BAD_REQUEST)?;
    decode_form(&bytes).map(Form)
  }
}

pub fn decode_form<T: Model + DeserializeOwned>(b: &Bytes) -> Result<T, StatusCode> {
  let Ty::Struct(s) = T::ty() else { return Err(StatusCode::INTERNAL_SERVER_ERROR) };
  serde_json::from_value(form::decode(&s, &form_urlencoded::parse(b).into_owned().collect::<Vec<_>>())).map_err(|_| StatusCode::BAD_REQUEST)
}

#[cfg(test)]
pub(crate) mod tests {
  use super::*;

  pub(crate) fn surface() -> Surface {
    surface_with(Settings::new("."))
  }
  pub(crate) fn surface_with(settings: Settings) -> Surface {
    surface_in(settings, None)
  }
  pub(crate) fn surface_dev(news: watch::Receiver<News>) -> Surface {
    surface_in(Settings::new("."), Some(news))
  }
  fn surface_in(settings: Settings, news: Option<watch::Receiver<News>>) -> Surface {
    let config = serde_json::from_value(serde_json::json!({"sources": [], "modules": {"always": [], "wanted": []}, "reader": {"language": "en-AU", "zone": "UTC", "follow": false}})).unwrap();
    let files = BTreeMap::from([
      ("app.css".into(), "app.css".into()),
      ("core.js".into(), "core.js".into()),
      ("surface.dev.js".into(), "surface.dev.js".into()),
    ]);
    Surface::new(
      config,
      &Places::new("."),
      settings.hosts(["app.test"]),
      Now::new(Release { id: "r".into(), files, ..Default::default() }, vec![], vec![], BTreeMap::new()),
      news,
      Window::DEV,
    )
  }
  async fn asks(app: &Router, method: &str, address: &str, heads: &[(&str, &str)]) -> (StatusCode, HeaderMap, String) {
    let r = heads.iter().fold(Request::builder().method(method).uri(address), |r, (n, v)| r.header(*n, *v)).body(Body::empty()).unwrap();
    let (head, body) = app.clone().oneshot(r).await.unwrap().into_parts();
    (head.status, head.headers, String::from_utf8(axum::body::to_bytes(body, 1 << 20).await.unwrap().to_vec()).unwrap())
  }
  fn app() -> Router {
    let s = surface();
    let failed = async || -> Result<(), Response> {
      Err(defer(|ask| {
        if ask.patch {
          ask.answer().toast("no").refused().send()
        } else {
          (StatusCode::NOT_FOUND, ask.address().to_string()).into_response()
        }
      }))
    };
    let inside =
      Router::new().route("/ask", get(async |ask: Ask| ask.address().to_string()).post(async || "done")).route("/fails", get(failed));
    let inside = s.around(inside);
    inside.merge(Router::new().route("/hook", axum::routing::post(async || "heard")))
  }

  #[tokio::test]
  async fn an_address_inside_the_layer_takes_posts_from_its_own_pages_only() {
    let app = app();
    assert_eq!(asks(&app, "POST", "/ask", &[]).await.0, StatusCode::FORBIDDEN);
    assert_eq!(asks(&app, "POST", "/ask", &[("sec-fetch-site", "cross-site")]).await.0, StatusCode::FORBIDDEN);
    assert_eq!(asks(&app, "POST", "/ask", &[("sec-fetch-site", "same-origin")]).await.0, StatusCode::OK);
    assert_eq!(asks(&app, "POST", "/hook", &[]).await.2, "heard");
    let (_, heads, said) = asks(&app, "GET", "/ask?q=1&_format=patch", &[]).await;
    assert_eq!((said.as_str(), heads.contains_key("x-content-type-options")), ("/ask?q=1", true));
  }
  #[tokio::test]
  async fn a_failure_is_answered_in_the_format_that_was_asked_for() {
    let app = app();
    let (status, _, said) = asks(&app, "GET", "/fails", &[]).await;
    assert_eq!((status, said.as_str()), (StatusCode::NOT_FOUND, "/fails"));
    let (status, _, said) = asks(&app, "GET", "/fails?_format=patch", &[]).await;
    assert!(status == StatusCode::UNPROCESSABLE_ENTITY && said.contains("data-toast"), "{status} {said}");
  }
}
