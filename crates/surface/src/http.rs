use crate::{
    Config, Drawn, Framing, Page, Places, Settings,
    changes::{Changes, topic},
    held::{self, Held},
    reads::{Counts, Mine, Own, Reading, Reads, clock, titled, until},
    release::{Compiled, Release},
    serve::Window,
    store::{Folder, Store},
};
use axum::{
    Router,
    body::Bytes,
    extract::{FromRequestParts, Path, Query, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, header, request::Parts},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{Route, get},
};
use base64::Engine;
use serde::{Serialize, de::DeserializeOwned};
use sha2::Digest;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    convert::Infallible,
    fmt::Display,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex, OnceLock, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use surface_view::{
    Model, Ty, View, form,
    ir::Plan,
    kept::{self, Kept},
    reader::Reader,
    render,
};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use tower::{Layer, Service};
use tower_http::compression::{
    CompressionLayer,
    predicate::{NotForContentType, Predicate, SizeAbove},
};

/// What an address asks for. It is part of the address, so a cache can never hand one out as another.
#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum Format {
    #[default]
    Page,
    Patch,
    Markdown,
}
const FORMAT: &str = "_format";
impl Format {
    /// Takes the format out of an address, so an app that builds links from its query cannot pass it on.
    fn split(uri: &Uri) -> (Format, Uri) {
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
    fn on(self, address: &str) -> String {
        let name = match self {
            Format::Page => return address.into(),
            Format::Patch => "patch",
            Format::Markdown => "md",
        };
        let (at, mark) = address.split_once('#').map_or((address, String::new()), |(a, m)| (a, format!("#{m}")));
        format!("{at}{}{FORMAT}={name}{mark}", if at.contains('?') { '&' } else { '?' })
    }
}
const BUILD: HeaderName = HeaderName::from_static("surface-build");
const KIND: HeaderName = HeaderName::from_static("surface-kind");
/// Elements to remember across every open page, at 16 bytes each.
const REMEMBERED: usize = 2_000_000;

pub(crate) struct Now {
    pub release: Release,
    pub plans: Vec<Plan>,
    pub texts: Vec<Plan>,
    letters: BTreeMap<String, String>,
    maps: HashMap<String, (String, String)>,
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
    shown: Mutex<HashMap<(String, String), String>>,
    at: String,
    among: bool,
    frame: Option<Framing>,
    leads: Vec<String>,
    #[cfg(feature = "tools")]
    parts: Vec<PathBuf>,
    remembers: Option<(String, String)>,
}

/// The running release, shared by every handler.
#[derive(Clone)]
pub struct Surface(Arc<Inner>);

fn loader(kind: &str) -> String {
    if kind.is_empty() { "core".into() } else { format!("core.{kind}") }
}
impl Now {
    pub(crate) fn new(release: Release, plans: Vec<Plan>, texts: Vec<Plan>, letters: BTreeMap<String, String>) -> Now {
        let kinds =
            release.files.keys().filter_map(|n| n.strip_prefix("core.")?.strip_suffix("js")).map(|k| k.trim_end_matches('.').to_string());
        let maps = kinds
            .map(|k| {
                let mut imports = release.imports.clone();
                imports.insert("@surface/core".into(), release.script(&loader(&k)).expect("just found"));
                let map = serde_json::json!({"imports": imports}).to_string();
                let hash = base64::prelude::BASE64_STANDARD.encode(sha2::Sha256::digest(map.as_bytes()));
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
        // Making everything twice is for tests, so a release has no way to be asked for it.
        let proofs = (cfg!(feature = "tools") && std::env::var_os("SURFACE_PROVE").is_some()).then(Mutex::default);
        Surface(Arc::new(Inner {
            remembers: config.remembers.script(),
            shown: Mutex::default(),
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
            held: Held::new(REMEMBERED, settings.key.as_deref()),
        }))
    }
    pub(crate) fn open(settings: Settings, places: &Places, pages: Vec<Page>) -> Result<Surface, String> {
        let b = Compiled::read(&places.build)?;
        b.fits(&pages)?;
        let window = Window::read(|n| std::env::var(n).ok())?;
        Ok(Surface::new(b.config, places, settings, Now::new(Release::read(&places.build)?, b.plans, b.texts, b.letters), None, window))
    }

    /// An app's own pages, with what every page needs around them: this release's files, live pages, compression, security headers, and an `Ask` for each handler. It refuses a POST that did not come from this site's own pages, so an address that others post to goes outside it and has to know its caller some other way.
    pub fn around(&self, pages: Router) -> Router {
        assert!(self.0.routes.set(pages.clone()).is_ok(), "around() takes all of an app's pages at once");
        pages.merge(self.own()).layer(self.layer())
    }
    /// Shows another of the app's pages to the same person, as if they had asked for it.
    pub(crate) fn visit<'a>(&'a self, ask: Ask) -> Pin<Box<dyn Future<Output = Response> + Send + 'a>> {
        Box::pin(async move {
            let Some(routes) = self.0.routes.get() else { return (StatusCode::INTERNAL_SERVER_ERROR, BARE).into_response() };
            let mut r = Request::new(axum::body::Body::empty());
            *r.uri_mut() = ask.path.parse().unwrap_or_default();
            *r.headers_mut() = (*ask.headers).clone();
            for h in [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::IF_NONE_MATCH] {
                r.headers_mut().remove(h);
            }
            r.extensions_mut().insert(ask.clone());
            settled(tower::ServiceExt::oneshot(routes.clone(), r).await.unwrap_or_else(|e| match e {}), &ask)
        })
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
        let at = |a: &str| format!("{}{a}", self.0.at);
        let own = Router::new().route(&at(crate::live::AT), get(crate::live::live));
        let own = if self.0.news.is_some() { own.route(&at("/dev/next"), get(news)).route(&at("/dev/layout"), get(sheet)) } else { own };
        let own = own.with_state(self.clone());
        if self.0.among { own } else { own.merge(files(vec![self.clone()])) }
    }
    fn layer(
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
            middleware::from_fn_with_state::<_, _, (State<Surface>, Request)>(self.clone(), guard),
        )
    }
    /// `/healthz/alive`, and `/healthz/ready`, which answers 503 once the program has been asked to stop.
    pub fn health(&self) -> Router {
        let s = self.clone();
        let ready = async move || if s.draining() { StatusCode::SERVICE_UNAVAILABLE } else { StatusCode::OK };
        Router::new().route("/healthz/alive", get(StatusCode::OK)).route("/healthz/ready", get(ready))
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
    pub fn draw<T: Drawn>(&self, model: &T, reader: &Reader) -> View {
        self.view(T::VIEW, model, reader)
    }
    pub(crate) fn lettered<T: Drawn>(&self, model: &T, reader: &Reader) -> (String, String) {
        let n = self.now();
        (
            n.view(T::VIEW, model, reader).to_string(),
            n.letters.get(T::VIEW).unwrap_or_else(|| panic!("mark {} as a letter in the app's pages", T::VIEW)).clone(),
        )
    }
    pub(crate) fn has_text(&self, name: &str) -> bool {
        self.now().texts.iter().any(|t| t.name == name)
    }
    pub fn files(&self) -> std::collections::BTreeMap<String, String> {
        self.now().release.files.clone()
    }
    /// What a view written by someone else, and read while the app runs, may use.
    #[cfg(feature = "tools")]
    pub fn offer(&self) -> crate::theme::Offer {
        crate::theme::Offer { parts: self.0.parts.clone(), assets: self.files(), modules: crate::check::modules(&self.0.config) }
    }
    /// These have just changed, for work that no request asked for. A handler says it with `ask.changed`.
    pub async fn changed(&self, topics: impl IntoIterator<Item = impl Display>) {
        let topics: Vec<u64> = topics.into_iter().map(topic).collect();
        self.reads().changes.mark(&topics);
        self.reads().changes.catch_up().await;
    }
    /// A reader who is nobody in particular, for a page that is the same for everyone.
    pub fn anyone(&self) -> Reader {
        let r = &self.0.config.reader;
        Reader::new(&r.language, &r.zone, None, Reader::now())
    }
}

pub fn cookie<'a>(h: &'a HeaderMap, name: &str) -> &'a str {
    h.get(header::COOKIE)
        .and_then(|c| c.to_str().ok())
        .into_iter()
        .flat_map(|c| c.split("; "))
        .find_map(|c| c.strip_prefix(name)?.strip_prefix('='))
        .unwrap_or("")
}

/// Who is asking, and whether they have a page to patch.
#[derive(Clone)]
pub struct Ask {
    pub surface: Surface,
    pub headers: Arc<HeaderMap>,
    pub reader: Reader,
    pub patch: bool,
    pub ahead: bool,
    format: Format,
    path: String,
    get: bool,
    now: Arc<Now>,
    pub(crate) who: Option<Arc<str>>,
    pub(crate) own: Arc<Own>,
    pub(crate) sent: Arc<Mutex<Vec<(String, String)>>>,
    pub(crate) receipts: Arc<Mutex<HashMap<String, String>>>,
    pub(crate) mine: Arc<Mutex<Option<Arc<Mine>>>>,
    wrote: Arc<std::sync::atomic::AtomicBool>,
    pub(crate) only: Option<Arc<HashSet<String>>>,
}

impl<S: Send + Sync> FromRequestParts<S> for Ask {
    type Rejection = (StatusCode, &'static str);
    async fn from_request_parts(p: &mut Parts, _: &S) -> Result<Ask, Self::Rejection> {
        p.extensions.get().cloned().ok_or((StatusCode::INTERNAL_SERVER_ERROR, BARE))
    }
}
const BARE: &str = "this address is outside surface.around()";

type Answer = Box<dyn FnOnce(&Ask) -> Response + Send>;
#[derive(Clone)]
struct Later(Arc<Mutex<Option<Answer>>>);
/// An answer made once it is known who is asking. An error's `into_response` can use it to become a page, a patch or a sign-in.
pub fn later(answer: impl FnOnce(&Ask) -> Response + Send + 'static) -> Response {
    let mut r = (StatusCode::INTERNAL_SERVER_ERROR, BARE).into_response();
    r.extensions_mut().insert(Later(Arc::new(Mutex::new(Some(Box::new(answer))))));
    r
}

/// The parts of a document that an app decides.
#[derive(Default)]
pub struct Document {
    pub title: String,
    /** One of `kinds` in surface.json, for a page that needs less than the rest of the app. */
    pub kind: &'static str,
    pub sheet: Option<String>,
    pub shared: bool,
    pub attrs: Vec<(&'static str, String)>,
    pub head: String,
    pub body: String,
    pub meta: Vec<(&'static str, String)>,
    pub canonical: String,
    pub live: bool,
    pub about: Option<serde_json::Value>,
    /** Shows other pages of this site inside it. */
    pub frames: bool,
    /** May be shown inside another page of this site, and leaves out what the outer program puts around a page. */
    pub framed: bool,
}

impl Ask {
    fn new(surface: Surface, r: &Request, format: Format) -> Ask {
        let c = &surface.0.config.reader;
        let zone = cookie(r.headers(), "zone").replace("%2F", "/");
        let reader = Reader::new(&c.language, &c.zone, (c.follow && !zone.is_empty()).then_some(&*zone), Reader::now());
        Ask {
            reader,
            patch: format == Format::Patch,
            format,
            path: r.uri().path_and_query().map_or("/".into(), |x| x.to_string()),
            ahead: r.headers().contains_key("surface-ahead"),
            get: safe(r.method()),
            headers: Arc::new(r.headers().clone()),
            now: surface.now(),
            who: None,
            own: Arc::default(),
            sent: Arc::default(),
            receipts: Arc::default(),
            mine: Arc::new(Mutex::new(Mine::read(cookie(r.headers(), &mine(&surface))).map(Arc::new))),
            wrote: Arc::default(),
            only: None,
            surface,
        }
    }
    pub(crate) fn elsewhere(&self, address: &str) -> Ask {
        Ask {
            path: address.into(),
            get: true,
            patch: true,
            format: Format::Patch,
            ahead: false,
            own: Arc::new(self.own.anew()),
            sent: Arc::default(),
            receipts: Arc::default(),
            only: None,
            now: self.surface.now(),
            reader: self.reader.later(Reader::now()),
            ..self.clone()
        }
    }
    /// Says who this is, so what is read for them is kept for nobody else. Without it, only what is the same for everyone is kept.
    pub fn known_as(mut self, who: impl Into<Arc<str>>) -> Ask {
        self.who = Some(who.into());
        self
    }
    /// Something to be read. The name says what, and whatever it depends on. It is read each time unless it says how it stays right.
    pub fn read(&self, name: impl Display) -> Reading<'_> {
        Reading::new(self.surface.reads(), &self.own, self.who.as_deref(), self.mine(), name.to_string())
    }
    pub(crate) fn mine(&self) -> Option<Arc<Mine>> {
        self.mine.lock().unwrap().clone()
    }
    /// The part being drawn is right until then, for something that changes by itself, such as an offer that ends.
    pub fn until(&self, when: surface_view::Moment) {
        until(when)
    }
    /// Names the page from inside one of its parts, when the name comes from what the part read.
    pub fn titled(&self, title: &str) {
        titled(title)
    }
    /// These have just changed. Say so once the change is saved, and before reading them again.
    pub async fn changed(&self, topics: impl IntoIterator<Item = impl Display>) {
        let topics: Vec<u64> = topics.into_iter().map(topic).collect();
        if topics.is_empty() {
            return;
        }
        let r = self.surface.reads();
        r.changes.mark(&topics);
        self.own.forget();
        let p = r.changes.catch_up().await;
        let mut m = self.mine.lock().unwrap();
        let had = m.take().filter(|m| m.when + KEPT.as_millis() as u64 > clock());
        let mut now = Mine { order: p.order, at: p.at, when: clock(), topics: topics.into_iter().collect(), all: false };
        if let Some(had) = had {
            now.all = had.all;
            now.topics.extend(&had.topics);
            if had.order == now.order {
                now.at = now.at.max(had.at)
            }
        }
        *m = Some(Arc::new(now));
        self.wrote.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn address(&self) -> &str {
        &self.path
    }
    pub fn reads(&self) -> bool {
        self.get
    }
    /// Prints every time as the clock reads at a place, for a page about somewhere rather than about its reader.
    pub fn at_place(mut self, zone: &str) -> Ask {
        self.reader = self.reader.at_place(zone, false);
        self
    }
    pub fn query(&self, n: &str) -> &str {
        self.path.split_once('?').map_or("", |x| x.1).split('&').find_map(|x| x.strip_prefix(n)?.strip_prefix('=')).unwrap_or("")
    }
    pub fn build(&self) -> String {
        self.now.release.id.clone()
    }
    pub fn cookie(&self, n: &str) -> &str {
        cookie(&self.headers, n)
    }
    /// Names one attempt to change something, or is empty when there is no script. A page that cannot tell whether an attempt got through sends it again under the same name.
    pub fn attempt(&self) -> &str {
        self.headers.get("idempotency-key").and_then(|k| k.to_str().ok()).unwrap_or("")
    }
    pub fn view<T: Serialize>(&self, name: &str, model: &T) -> View {
        self.now.view(name, model, &self.reader)
    }
    pub(crate) fn kept_from<T: Drawn>(&self, model: &T) -> Kept {
        kept::keep(plan(&self.now.plans, T::VIEW), &serde_json::to_value(model).unwrap(), &self.reader, u64::MAX)
            .expect("nothing limits this")
    }
    pub fn draw<T: Drawn>(&self, model: &T) -> View {
        self.view(T::VIEW, model)
    }
    /// The version of a region that the page asking has on it.
    pub(crate) fn holds(&self, id: &str) -> Option<&str> {
        self.headers.get("surface-holds")?.to_str().ok()?.split(',').find_map(|h| h.strip_prefix(id)?.strip_prefix('='))
    }
    pub fn answer(&self) -> Patch<'_> {
        Patch { ask: self, kind: "", body: String::new(), short: None, status: StatusCode::OK, plain: true, shared: false }
    }

    pub fn wants_markdown(&self) -> bool {
        self.format == Format::Markdown
            || self.headers.get(header::ACCEPT).is_some_and(|a| a.to_str().unwrap_or("").contains("text/markdown"))
    }
    /// This page as markdown. A request that only asked in its headers is sent to the address that says so.
    pub fn markdown(&self, text: String) -> Response {
        if self.format == Format::Markdown {
            return ([(header::CONTENT_TYPE, "text/markdown; charset=utf-8"), (header::CACHE_CONTROL, "public, max-age=60")], text)
                .into_response();
        }
        ([(header::CACHE_CONTROL, "no-store"), (header::VARY, "accept")], Redirect::temporary(&Format::Markdown.on(&self.path)))
            .into_response()
    }
    /// One page, whole or as changes to the page that is open.
    pub fn page(&self, regions: &[(&str, View)], d: Document) -> Response {
        if self.patch {
            return regions
                .iter()
                .fold(Patch { shared: d.shared, ..self.answer().of(d.kind).title(&d.title) }, |a, (id, v)| {
                    a.part(id, &held::Drawn::new(v.as_str()), "")
                })
                .send();
        }
        self.whole(
            &regions
                .iter()
                .map(|(id, v)| (*id, held::Drawn::new(v.as_str())))
                .collect::<Vec<_>>()
                .iter()
                .map(|(id, d)| (*id, d))
                .collect::<Vec<_>>(),
            "",
            d,
        )
    }
    /// `inside` is what the page is told it holds of the parts within these.
    pub(crate) fn whole(&self, regions: &[(&str, &held::Drawn<'_>)], inside: &str, mut d: Document) -> Response {
        let held: Vec<String> = if d.shared {
            vec![]
        } else {
            regions
                .iter()
                .filter_map(|(id, v)| Some(format!("{id}={}", self.fingerprint(id, v, None)?.0)))
                .chain((!inside.is_empty()).then(|| inside.into()))
                .collect()
        };
        if !held.is_empty() {
            d.attrs.push(("data-holds", held.join(",")))
        }
        if d.live && !self.now.release.imports.contains_key("@surface/follow") {
            eprintln!("{} is live, and nothing in the browser follows it: add `follow` to the modules in surface.json", self.path)
        } else if d.live && held.iter().any(|h| h.contains('~')) {
            d.body += &format!(
                "<div data-island=\"@surface/follow\" data-load=\"idle\" data-at=\"{}{}\" hidden></div>",
                self.surface.0.at,
                crate::live::AT
            )
        }
        d.body = regions.iter().map(|r| &*r.1.html).collect::<String>() + &d.body;
        if self.dev() {
            self.remember(&d.body)
        }
        self.document(d)
    }
    fn dev(&self) -> bool {
        self.surface.0.news.is_some()
    }
    /// While an app is written, remembers how a page draws each element that has an `id`.
    fn remember(&self, html: &str) {
        let mut shown = self.surface.0.shown.lock().unwrap();
        for (id, is) in heads(html) {
            shown.insert((self.path.split('?').next().unwrap_or("").into(), id.into()), is);
        }
    }
    /// Says when an answer draws an element unlike the page it is for, which shows as a jump when it arrives.
    fn compare(&self, id: &str, html: &str) {
        if !self.dev() {
            return;
        }
        let Some(page) = self.headers.get(header::REFERER).and_then(|r| r.to_str().ok()?.parse::<Uri>().ok()).map(|u| u.path().to_string())
        else {
            return;
        };
        let Some((_, now)) = heads(html).into_iter().find(|h| h.0 == id) else { return };
        if let Some(was) = self.surface.0.shown.lock().unwrap().get(&(page.clone(), id.into())).filter(|w| **w != now) {
            eprintln!(
                "`{id}` is drawn as {was} on {page}, and as {now} in the answer from {}. Make it a part, and use that part in both",
                self.path
            )
        }
    }
    /// What a page is told it holds of a region, and the region without what the page already has.
    pub(crate) fn fingerprint(&self, id: &str, v: &held::Drawn<'_>, had: Option<&str>) -> Option<(String, Option<Arc<str>>)> {
        let receipt = self.receipts.lock().unwrap().get(id).cloned().unwrap_or_default();
        let sent = self.surface.0.held.send(v, had.map(print), !receipt.is_empty())?;
        let is = sent.is + &receipt;
        self.sent.lock().unwrap().push((id.into(), is.clone()));
        Some((is, sent.short))
    }
    /// The page again, with what was wrong. Someone with no script gets all of it.
    pub fn refuse(&self, regions: &[(&str, View)], d: Document) -> Response {
        if self.patch {
            return regions.iter().fold(self.answer(), |a, (id, v)| a.part(id, &held::Drawn::new(v.as_str()), "")).refused().send();
        }
        let mut r = self.page(regions, d);
        *r.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
        r
    }

    pub fn document(&self, d: Document) -> Response {
        let (now, inner) = (&self.now, &self.surface.0);
        let file = |n: &str| format!("/assets/{}", now.release.files[n]);
        let mut attrs = format!(" lang=\"{}\" data-build=\"{}\"", inner.config.reader.language, now.release.id);
        let mut extra = String::new();
        if let Some(n) = &inner.news {
            attrs += &format!(" data-dev=\"{}\" data-from=\"{}\"", n.borrow().at, inner.at);
            extra = format!("<script type=\"module\" src=\"{}\"></script>", file("surface.dev.js"))
        }
        if !d.shared {
            for (name, value) in inner.config.remembers.attrs(&self.headers) {
                attrs += &format!(" data-{name}=\"{value}\"")
            }
        }
        let (first, first_hash) = inner
            .remembers
            .as_ref()
            .filter(|_| d.shared)
            .map_or_else(Default::default, |(script, hash)| (format!("<script>{script}</script>"), format!(" 'sha256-{hash}'")));
        for (k, v) in &d.attrs {
            attrs += &if v.is_empty() { format!(" {k}") } else { format!(" {k}=\"{}\"", escape(v)) }
        }
        let face =
            now.release.face.as_ref().filter(|_| d.sheet.is_none()).and_then(|f| now.release.files.get(f)).map_or(String::new(), |f| {
                format!("<link rel=\"preload\" href=\"/assets/{f}\" as=\"font\" type=\"font/woff2\" crossorigin>")
            });
        let kind = if now.maps.contains_key(d.kind) {
            d.kind
        } else {
            eprintln!("{} is of the kind `{}`, which surface.json does not list under `kinds`", self.path, d.kind);
            ""
        };
        let (map, map_hash) = &now.maps[kind];
        if !kind.is_empty() {
            attrs += &format!(" data-kind=\"{kind}\"")
        }
        let mut head: String = d
            .meta
            .iter()
            .filter(|m| !m.1.is_empty())
            .map(|(k, v)| format!("<meta {}=\"{k}\" content=\"{}\">", if k.starts_with("og:") { "property" } else { "name" }, escape(v)))
            .collect();
        if let Some(f) = now.release.files.get("favicon.svg") {
            head += &format!("<link rel=\"icon\" type=\"image/svg+xml\" href=\"/assets/{f}\">")
        }
        if !d.canonical.is_empty() {
            head += &format!("<link rel=\"canonical\" href=\"{}\">", escape(&d.canonical))
        }
        if let Some(a) = &d.about {
            head += &format!("<script type=\"application/ld+json\">{}</script>", a.to_string().replace('<', "\\u003c"))
        }
        head += &d.head;
        let frame = inner.frame.as_ref().filter(|_| !d.framed).map(|f| f(self)).unwrap_or_default();
        head += &frame.head;
        let html = format!(
            "<!doctype html><html{attrs}><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{}</title>{first}{face}<link rel=\"stylesheet\" href=\"{}\"{}>{}<script type=\"importmap\">{}</script>{extra}<script type=\"module\" src=\"{}\"></script></head><body>{}{}</body></html>",
            escape(&d.title),
            d.sheet.as_deref().map_or_else(|| file("app.css"), String::from),
            if d.sheet.is_none() { " data-sheet" } else { "" },
            head,
            map,
            file(&format!("{}.js", loader(kind))),
            frame.body,
            d.body
        );
        (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, if d.shared && inner.news.is_none() { "public, max-age=60" } else { "private, no-cache" }),
                (header::VARY, if d.shared { "accept" } else { "cookie" }),
                (
                    header::CONTENT_SECURITY_POLICY,
                    &policy(
                        &self.surface.origin(&self.headers),
                        map_hash,
                        &first_hash,
                        &inner.config.styles,
                        &inner.leads,
                        if inner.news.is_some() || d.framed { "'self'" } else { "'none'" },
                        d.frames,
                    ),
                ),
            ],
            html,
        )
            .into_response()
    }
}

pub(crate) fn streaming(body: axum::body::Body) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-store"),
            (HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        body,
    )
        .into_response()
}

#[derive(Clone, Copy)]
pub enum At<'a> {
    Start,
    End,
    Before(&'a str),
}

/// Changes to a page that is already open.
pub struct Patch<'a> {
    ask: &'a Ask,
    kind: &'static str,
    body: String,
    short: Option<String>,
    status: StatusCode,
    plain: bool,
    shared: bool,
}
impl Patch<'_> {
    fn write(&mut self, part: &str) {
        self.body += part;
        if let Some(s) = &mut self.short {
            *s += part
        }
    }
    fn add(mut self, kind: &str, value: &str, body: &str) -> Self {
        self.write(&format!("<template data-{kind}=\"{}\">{body}</template>", escape(value)));
        self
    }
    pub fn title(self, t: &str) -> Self {
        self.add("title", "", &escape(t))
    }
    /// Replaces an element. A page that says what it holds of it is sent only what differs.
    pub fn region(self, id: &str, html: &View) -> Self {
        self.ask.compare(id, html.as_str());
        self.part(id, &held::Drawn::new(html.as_str()), "")
    }
    pub(crate) fn part(mut self, id: &str, v: &held::Drawn<'_>, inside: &str) -> Self {
        let had = self.ask.holds(id);
        let Some((is, short)) = (!self.shared).then(|| self.ask.fingerprint(id, v, had)).flatten() else {
            return self.add("region", id, &v.html);
        };
        let open = format!(
            "<template data-region=\"{}\" data-is=\"{is}\"{}",
            escape(id),
            if inside.is_empty() { String::new() } else { format!(" data-holds=\"{inside}\"") }
        );
        let whole = format!("{open}>{}</template>", v.html);
        if let (Some(s), Some(had)) = (short, had) {
            self.short.get_or_insert_with(|| self.body.clone()).push_str(&format!("{open} data-was=\"{had}\">{s}</template>"))
        } else if let Some(s) = &mut self.short {
            *s += &whole
        }
        self.body += &whole;
        self
    }
    pub fn put(mut self, list: &str, at: At<'_>, html: &View) -> Self {
        self.place(list, at, "", &html.to_string());
        self
    }
    pub fn words(self, id: &str, words: &str) -> Self {
        self.add("words", id, &escape(words))
    }
    pub fn shift(mut self, id: &str, list: &str, at: At<'_>) -> Self {
        self.place(list, at, id, "");
        self
    }
    pub fn gone(self, id: &str) -> Self {
        self.add("gone", id, "")
    }
    /// Names the request this came from, so a page that guessed at it can let its guess go.
    pub fn by(self, key: &str) -> Self {
        if key.is_empty() { self } else { self.add("by", key, "") }
    }
    pub(crate) fn html(self) -> String {
        self.body
    }
    /// For a page that is the same for everyone, whose answers a cache may keep.
    pub(crate) fn public(mut self) -> Self {
        self.shared = true;
        self
    }
    /// The page this opens is kept up to date, which the page it is opened from may not be.
    pub(crate) fn follows(mut self) -> Self {
        let at = format!("{}{}", self.ask.surface.0.at, crate::live::AT);
        self.write(&format!("<template data-follow=\"{at}\"></template>"));
        self
    }
    pub(crate) fn of(mut self, kind: &'static str) -> Self {
        self.kind = kind;
        self
    }
    /// This leaves out something the page holds, so it is right for that page alone.
    pub(crate) fn partly(mut self) -> Self {
        self.short.get_or_insert_with(|| self.body.clone());
        self
    }
    /// Says this with the page the person is on, brought up to date with what they have just changed. Someone with no script goes to `otherwise`, and so does everyone when the page they were on has gone.
    pub async fn again(mut self, otherwise: &str) -> Response {
        let ask = self.ask;
        if !ask.patch {
            return Redirect::to(otherwise).into_response();
        }
        let from = ask
            .headers
            .get(header::REFERER)
            .and_then(|r| r.to_str().ok()?.parse::<Uri>().ok())
            .filter(|u| u.host().is_some_and(|h| h == host(&ask.headers).split(':').next().unwrap_or("")))
            .and_then(|u| u.path_and_query().map(|p| p.to_string()));
        let r = ask.surface.visit(ask.elsewhere(from.as_deref().unwrap_or(otherwise))).await;
        if r.status() != StatusCode::OK || !r.headers().contains_key(BUILD) {
            return self.to(otherwise).send();
        }
        let Ok(b) = axum::body::to_bytes(r.into_body(), usize::MAX).await else { return self.to(otherwise).send() };
        // What this fills may be inside what the page redraws, so the page goes first and this goes whole.
        self.body.insert_str(0, &String::from_utf8_lossy(&b));
        self.short = None;
        self.send()
    }
    fn place(&mut self, list: &str, at: At<'_>, id: &str, body: &str) {
        let at = match at {
            At::Start => "start",
            At::End => "end",
            At::Before(id) => id,
        };
        let moved = if id.is_empty() { String::new() } else { format!(" data-move=\"{}\"", escape(id)) };
        self.write(&format!("<template data-into=\"{}\" data-at=\"{}\"{moved}>{body}</template>", escape(list), escape(at)));
    }
    pub fn toast(mut self, words: &str) -> Self {
        self.plain = false;
        self.add("toast", "", &escape(words))
    }
    pub fn to(mut self, path: &str) -> Self {
        self.plain = false;
        self.add("location", path, "")
    }
    /// Opens a dialog that this answer has filled.
    pub fn open(mut self, id: &str) -> Self {
        self.plain = false;
        self.add("open", id, "")
    }
    pub fn refused(mut self) -> Self {
        self.status = StatusCode::UNPROCESSABLE_ENTITY;
        self
    }
    /// Nobody is signed in any more. A page that asked for another page goes there in full; anything else shows this and stays as it is.
    pub fn signed_out(mut self) -> Self {
        self.status = StatusCode::UNAUTHORIZED;
        self
    }
    pub fn send(self) -> Response {
        let kind = self.kind;
        let mut r = self.sent();
        if !kind.is_empty() {
            r.headers_mut().insert(KIND, HeaderValue::from_static(kind));
        }
        r
    }
    fn sent(self) -> Response {
        let id = self.ask.build();
        // A shortened answer means nothing to a page that holds something else, so no cache may keep one.
        let head = [
            (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
            (
                header::CACHE_CONTROL,
                if self.shared {
                    "public, max-age=60"
                } else if self.short.is_some() {
                    "no-store"
                } else {
                    "private, no-cache"
                }
                .into(),
            ),
            (header::VARY, if self.shared { "accept" } else { "cookie" }.into()),
            (BUILD, id.clone()),
        ];
        if !self.ask.get || !self.plain {
            return (self.status, head, self.short.unwrap_or(self.body)).into_response();
        }
        let tag = format!("\"{}\"", surface_view::digest(self.body.as_bytes()));
        if self.ask.headers.get(header::IF_NONE_MATCH).is_some_and(|t| t.to_str().is_ok_and(|t| t.trim_start_matches("W/") == tag)) {
            return (StatusCode::NOT_MODIFIED, [(BUILD, id)]).into_response();
        }
        (self.status, head, [(header::ETAG, format!("W/{tag}"))], self.short.unwrap_or(self.body)).into_response()
    }
}

/// Each element with an `id`, and what it looks like from outside: its tag, classes and role.
fn heads(html: &str) -> Vec<(&str, String)> {
    let of = |tag: &'_ str, n: &str| -> Option<String> {
        tag.split_once(&format!(" {n}=\"")).and_then(|x| x.1.split_once('"')).map(|x| format!("{n}=\"{}\"", x.0))
    };
    html.split('<')
        .skip(1)
        .filter_map(|t| {
            let tag = &t[..t.find('>')?];
            let id = tag.split_once(" id=\"")?.1.split_once('"')?.0;
            Some((
                id,
                format!(
                    "<{}>",
                    [tag.split(' ').next().map(String::from), of(tag, "class"), of(tag, "role")]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
            ))
        })
        .collect()
}
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

/// Reads a form into its model. A field that was not sent keeps the model's own default.
pub fn take<T: Model + DeserializeOwned>(b: &Bytes) -> Result<T, StatusCode> {
    let Ty::Struct(s) = T::ty() else { return Err(StatusCode::INTERNAL_SERVER_ERROR) };
    serde_json::from_value(form::decode(&s, &form_urlencoded::parse(b).into_owned().collect::<Vec<_>>()))
        .map_err(|_| StatusCode::BAD_REQUEST)
}

fn policy(at: &str, map: &str, first: &str, styles: &[String], leads: &[String], framed: &str, frames: bool) -> String {
    let frames = if frames { "frame-src 'self'; " } else { "" };
    let styles: String = styles.iter().map(|s| format!(" {at}{s}")).collect();
    let leads: String = leads.iter().map(|s| format!(" {s}")).collect();
    format!(
        "default-src 'none'; script-src {at}/assets/ 'sha256-{map}'{first}; style-src {at}/assets/{styles}; connect-src 'self'; img-src 'self'; font-src {at}/assets/; form-action 'self'{leads}; base-uri 'none'; {frames}frame-ancestors {framed}; require-trusted-types-for 'script'; trusted-types surface"
    )
}

fn host(h: &HeaderMap) -> &str {
    h.get(header::HOST).and_then(|x| x.to_str().ok()).unwrap_or("")
}
impl Surface {
    fn public(&self, h: &HeaderMap) -> bool {
        self.0.hosts.iter().any(|n| n == host(h))
    }
    /// Sources name a folder on this host, so the policy follows whichever known name the browser used.
    fn origin(&self, h: &HeaderMap) -> String {
        let at = host(h);
        if self.public(h) {
            return format!("https://{at}");
        }
        let (name, port) = at.split_once(':').unwrap_or((at, ""));
        if matches!(name, "127.0.0.1" | "localhost") && port.bytes().all(|b| b.is_ascii_digit()) {
            format!("http://{at}")
        } else {
            "http://127.0.0.1".into()
        }
    }
}
const EVERY: [(HeaderName, HeaderValue); 5] = [
    (header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
    (header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin")),
    (HeaderName::from_static("cross-origin-opener-policy"), HeaderValue::from_static("same-origin")),
    (HeaderName::from_static("cross-origin-resource-policy"), HeaderValue::from_static("same-origin")),
    (HeaderName::from_static("permissions-policy"), HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=()")),
];

fn safe(m: &Method) -> bool {
    matches!(*m, Method::GET | Method::HEAD)
}

/// The cookie that says what a person has just changed, and how long a copy of the server might take to hear of it.
fn mine(s: &Surface) -> String {
    format!("surface-mine{}", s.0.at.replace('/', "-"))
}
const KEPT: Duration = Duration::from_secs(60);
pub(crate) fn print(held: &str) -> &str {
    held.split('~').next().unwrap_or("")
}
fn settled(mut a: Response, ask: &Ask) -> Response {
    while let Some(Later(l)) = a.extensions_mut().remove() {
        if let Some(answer) = l.lock().unwrap().take() {
            a = answer(ask)
        }
    }
    a
}

async fn guard(State(s): State<Surface>, mut r: Request, next: Next) -> Response {
    let safe = safe(r.method());
    if !safe && r.headers().get("sec-fetch-site").is_none_or(|s| s != "same-origin") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (format, uri) = Format::split(r.uri());
    if format == Format::Patch && safe && r.headers().get("sec-fetch-dest").is_some_and(|d| d == "document") {
        return Redirect::to(&uri.to_string()).into_response();
    }
    *r.uri_mut() = uri;
    let strict = s.0.news.is_none() && s.public(r.headers());
    let ask = Ask::new(s, &r, format);
    r.extensions_mut().insert(ask.clone());
    let mut a = settled(next.run(r).await, &ask);
    if ask.wrote.load(std::sync::atomic::Ordering::Relaxed)
        && let Some(m) = ask.mine()
        && let Ok(c) = HeaderValue::from_str(&format!(
            "{}={}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax",
            mine(&ask.surface),
            m.text(),
            KEPT.as_secs()
        ))
    {
        a.headers_mut().append(header::SET_COOKIE, c);
    }
    if a.status().is_redirection()
        && let Some(to) = a
            .headers()
            .get(header::LOCATION)
            .and_then(|l| l.to_str().ok())
            .filter(|l| l.starts_with('/') && !l.starts_with("//") && !l.contains(FORMAT))
        && let Ok(to) = HeaderValue::from_str(&format.on(to))
    {
        a.headers_mut().insert(header::LOCATION, to);
    }
    if cfg!(feature = "tools")
        && let Ok(v) = HeaderValue::from_str(&ask.own.tally.said())
    {
        a.headers_mut().append("server-timing", v);
    }
    for (name, value) in EVERY {
        a.headers_mut().entry(name).or_insert(value);
    }
    if strict {
        a.headers_mut().entry(header::STRICT_TRANSPORT_SECURITY).or_insert(HeaderValue::from_static("max-age=63072000"));
    }
    a
}

const FOREVER: &str = "public, max-age=31536000, immutable";

/// One address for the files of every surface here, so a file that two of them share is fetched once.
pub(crate) fn files(of: Vec<Surface>) -> Router {
    Router::new().route("/assets/{f}", get(asset)).with_state(Arc::from(of))
}
/// This release's files come from the image, and older ones from the store. A name never changes meaning, so a hit is kept for good and a miss is not kept at all.
async fn asset(State(all): State<Arc<[Surface]>>, Path(f): Path<String>, h: HeaderMap) -> Response {
    let miss = |c: StatusCode| (c, [(header::CACHE_CONTROL, "no-store")]).into_response();
    let Some(end) = f.rsplit('.').next().filter(|_| !f.contains(['/', '\\']) && !f.starts_with('.')) else {
        return miss(StatusCode::NOT_FOUND);
    };
    let kind = match end {
        "css" => "text/css",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "js" => "text/javascript",
        _ => return miss(StatusCode::NOT_FOUND),
    };
    let small = h.get(header::ACCEPT_ENCODING).is_some_and(|e| e.to_str().unwrap_or("").split(',').any(|e| e.trim() == "br"));
    for (s, (name, br)) in
        all.iter().flat_map(|s| [(format!("{f}.br"), true), (f.clone(), false)].map(|n| (s, n))).filter(|x| small || !x.1.1)
    {
        let found = match tokio::fs::read(s.0.build.join("assets").join(&name)).await {
            Ok(b) => Some(b),
            Err(_) => match s.0.store.get(&format!("assets/{name}")).await {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("the store did not answer for {name}: {e}");
                    return miss(StatusCode::BAD_GATEWAY);
                }
            },
        };
        if let Some(b) = found {
            let mut r =
                ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, FOREVER), (header::VARY, "accept-encoding")], b).into_response();
            if br {
                r.headers_mut().insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
            }
            return r;
        }
    }
    miss(StatusCode::NOT_FOUND)
}

#[derive(Clone, Default)]
pub(crate) struct News {
    pub at: u64,
    pub full: u64,
    pub css: String,
    pub faults: String,
}
async fn news(State(s): State<Surface>, Query(q): Query<HashMap<String, String>>) -> Response {
    let mut n = s.0.news.clone().expect("only the dev loop has news");
    let seen: u64 = q.get("seen").and_then(|s| s.parse().ok()).unwrap_or(0);
    tokio::select! { _ = tokio::time::timeout(Duration::from_secs(20), n.wait_for(|n| n.at != seen)) => {}, _ = s.stopped() => {} }
    let n = n.borrow().clone();
    serde_json::json!({"at": n.at, "full": n.full, "css": n.css, "faults": n.faults}).to_string().into_response()
}

async fn sheet(State(s): State<Surface>) -> Response {
    let (ask, script) = (serde_json::to_string(&s.0.config.layout).unwrap(), s.now().release.files["surface.sheet.js"].clone());
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Layout</title><script type=\"module\" src=\"/assets/{script}\"></script></head><body data-layout=\"{}\"></body></html>",
        escape(&ask)
    );
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; script-src 'self'; frame-src 'self'"),
        ],
        html,
    )
        .into_response()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tower::ServiceExt;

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
        assert_eq!(Format::Patch.on("/a#b"), "/a?_format=patch#b");
        assert_eq!(Format::Patch.on("/a?q=1"), "/a?q=1&_format=patch");
        assert_eq!(Format::Page.on("/a"), "/a");
    }

    pub(crate) fn surface() -> Surface {
        let config = serde_json::from_value(serde_json::json!({"sources": [], "modules": {"always": [], "wanted": []}, "reader": {"language": "en-AU", "zone": "UTC", "follow": false}})).unwrap();
        Surface::new(
            config,
            &Places::new("."),
            Settings::new(".").hosts(["app.test"]),
            Now::new(Release { id: "r".into(), ..Default::default() }, vec![], vec![], BTreeMap::new()),
            None,
            Window::DEV,
        )
    }
    async fn asks(app: &Router, method: &str, address: &str, heads: &[(&str, &str)]) -> (StatusCode, HeaderMap, String) {
        let r = heads
            .iter()
            .fold(Request::builder().method(method).uri(address), |r, (n, v)| r.header(*n, *v))
            .body(axum::body::Body::empty())
            .unwrap();
        let (head, body) = app.clone().oneshot(r).await.unwrap().into_parts();
        (head.status, head.headers, String::from_utf8(axum::body::to_bytes(body, 1 << 20).await.unwrap().to_vec()).unwrap())
    }
    fn app() -> Router {
        let s = surface();
        let failed = async || -> Result<(), Response> {
            Err(later(|ask| {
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
        inside.merge(
            Router::new()
                .route("/hook", axum::routing::post(async || "heard"))
                .route("/bare", get(async |_: Ask| ""))
                .route("/bare/fails", get(failed)),
        )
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
    #[tokio::test]
    async fn an_address_outside_the_layer_says_what_it_is_missing() {
        for at in ["/bare", "/bare/fails"] {
            let (status, _, said) = asks(&app(), "GET", at, &[]).await;
            assert_eq!((status, said.as_str()), (StatusCode::INTERNAL_SERVER_ERROR, BARE));
        }
    }
    #[test]
    fn a_policy_names_only_hosts_the_app_knows() {
        let from = |h: &str| surface().origin(&HeaderMap::from_iter([(header::HOST, HeaderValue::from_str(h).unwrap())]));
        assert_eq!(
            [from("app.test"), from("localhost:4400"), from("127.0.0.1:80"), from("evil.test"), from("localhost:80;x")],
            ["https://app.test", "http://localhost:4400", "http://127.0.0.1:80", "http://127.0.0.1", "http://127.0.0.1"]
        );
    }
}
