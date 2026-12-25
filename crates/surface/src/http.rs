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
pub(crate) use {document::seal, news::News, patch::print};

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
    Json, Router,
    body::{Body, Bytes},
    extract::{FromRequest, Request, State},
    http::{
        HeaderMap, HeaderName, StatusCode,
        header::{self, AsHeaderName},
    },
    middleware,
    response::{IntoResponse, Response},
    routing::{Route, get},
};
use format::Format;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;
use shown::Shown;
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    convert::Infallible,
    fmt::Display,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex, OnceLock, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};
use surface_view::{Model, Ty, View, form, ir::Plan, reader::Reader, render};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use tower::{Layer, Service, ServiceExt};
use tower_http::compression::{
    CompressionLayer,
    predicate::{NotForContentType, Predicate, SizeAbove},
};

pub(crate) const BUILD: HeaderName = HeaderName::from_static("surface-build");
const OUTLINES: usize = 2_000_000;
const SHARED: &str = "public, max-age=60";
const OWN: &str = "private, no-cache";

pub(crate) struct Now {
    pub release: Release,
    pub plans: Vec<Plan>,
    pub texts: Vec<Plan>,
    letters: BTreeMap<String, String>,
    maps: HashMap<String, (String, String)>,
}
fn loader(kind: &str) -> String {
    if kind.is_empty() { "core".into() } else { format!("core.{kind}") }
}
fn plan<'a>(plans: &'a [Plan], name: &str) -> &'a Plan {
    plans.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("add {name} to the app's pages"))
}
impl Now {
    fn view<T: Serialize>(&self, name: &str, model: &T, reader: &Reader) -> View {
        render::draw(plan(&self.plans, name), &serde_json::to_value(model).unwrap(), reader)
    }
}
struct Inner {
    config: Config,
    build: PathBuf,
    store: Arc<dyn Store>,
    hosts: Vec<String>,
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
}

#[derive(Clone)]
pub struct Surface(Arc<Inner>);

impl Now {
    pub(crate) fn new(release: Release, plans: Vec<Plan>, texts: Vec<Plan>, letters: BTreeMap<String, String>) -> Now {
        let kinds =
            release.files.keys().filter_map(|n| n.strip_prefix("core.")?.strip_suffix("js")).map(|k| k.trim_end_matches('.').to_string());
        let maps = kinds
            .map(|k| {
                let mut imports = release.imports.clone();
                imports.insert("@surface/core".into(), release.script(&loader(&k)).expect("just found"));
                let map = serde_json::json!({"imports": imports}).to_string();
                let hash = seal(&map);
                (k, (map, hash))
            })
            .collect();
        let plans = plans.into_iter().map(|p| p.placed(&|n| release.script(n))).collect();
        Now { release, plans, texts, letters, maps }
    }
}

impl Surface {
    pub(crate) fn new(
        config: Config,
        p: &Places,
        settings: Settings,
        now: Now,
        news: Option<watch::Receiver<News>>,
        window: Window,
    ) -> Surface {
        let changes = settings.changes.unwrap_or_else(Changes::unheard);
        changes.follow();
        let proofs = (cfg!(feature = "tools") && std::env::var_os("SURFACE_PROVE").is_some()).then(Mutex::default);
        Surface(Arc::new(Inner {
            remembers: config.remembers.script(),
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
            now: RwLock::new(Arc::new(now)),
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
        pages.merge(self.own()).layer(self.layer())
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
        Ok((status, kind, String::from_utf8_lossy(&b).into_owned()))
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
        let own = if self.0.news.is_some() { own.merge(news::routes(at)) } else { own }.with_state(self.clone());
        if self.0.among { own } else { own.merge(files(vec![self.clone()])) }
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
        let small = SizeAbove::new(256)
            .and(NotForContentType::IMAGES)
            .and(NotForContentType::new("font/"))
            .and(NotForContentType::new("text/event-stream"));
        (
            CompressionLayer::new().compress_when(small),
            middleware::from_fn_with_state::<_, _, (State<Surface>, Request)>(self.clone(), guard::guard),
        )
    }
    pub fn health(&self) -> Router {
        let s = self.clone();
        let said = |status: &str| Json(json!({"status": status, "surface": env!("CARGO_PKG_VERSION")}));
        let ready =
            async move || if s.draining() { (StatusCode::SERVICE_UNAVAILABLE, said("draining")) } else { (StatusCode::OK, said("ready")) };
        Router::new().route("/healthz/alive", get(async move || said("alive"))).route("/healthz/ready", get(ready))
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
    pub(crate) fn swap(&self, n: Now) {
        *self.0.now.write().unwrap() = Arc::new(n)
    }
    pub(crate) fn now(&self) -> Arc<Now> {
        self.0.now.read().unwrap().clone()
    }

    pub fn view<T: Serialize>(&self, name: &str, model: &T, reader: &Reader) -> View {
        self.now().view(name, model, reader)
    }
    pub fn text<T: Serialize>(&self, name: &str, model: &T, reader: &Reader) -> String {
        render::render(plan(&self.now().texts, name), &serde_json::to_value(model).unwrap(), reader)
    }
    pub fn draw<T: ViewModel>(&self, model: &T, reader: &Reader) -> View {
        self.view(T::VIEW, model, reader)
    }
    pub(crate) fn letter_parts<T: ViewModel>(&self, model: &T, reader: &Reader) -> (String, String, Option<String>) {
        let n = self.now();
        let value = serde_json::to_value(model).unwrap();
        let body = render::draw(plan(&n.plans, T::VIEW), &value, reader).to_string();
        let css = n.letters.get(T::VIEW).unwrap_or_else(|| panic!("mark {} as a letter in the app's pages", T::VIEW)).clone();
        let text = n.texts.iter().find(|t| t.name == T::VIEW).map(|p| render::render(p, &value, reader));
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
        let r = &self.0.config.reader;
        Reader::new(&r.language, &r.zone, None, Reader::now())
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
    serde_json::from_value(form::decode(&s, &form_urlencoded::parse(b).into_owned().collect::<Vec<_>>()))
        .map_err(|_| StatusCode::BAD_REQUEST)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn surface() -> Surface {
        surface_with(Settings::new("."))
    }
    pub(crate) fn surface_with(settings: Settings) -> Surface {
        let config = serde_json::from_value(serde_json::json!({"sources": [], "modules": {"always": [], "wanted": []}, "reader": {"language": "en-AU", "zone": "UTC", "follow": false}})).unwrap();
        Surface::new(
            config,
            &Places::new("."),
            settings.hosts(["app.test"]),
            Now::new(Release { id: "r".into(), ..Default::default() }, vec![], vec![], BTreeMap::new()),
            None,
            Window::DEV,
        )
    }
    async fn asks(app: &Router, method: &str, address: &str, heads: &[(&str, &str)]) -> (StatusCode, HeaderMap, String) {
        let r =
            heads.iter().fold(Request::builder().method(method).uri(address), |r, (n, v)| r.header(*n, *v)).body(Body::empty()).unwrap();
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
