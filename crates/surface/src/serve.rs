use crate::Surface;
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, header},
    middleware::{Next, from_fn_with_state},
    response::Response,
};
use std::{
    future::{Future, IntoFuture, pending},
    io,
    time::Duration,
};
use tokio::{
    net::TcpListener,
    signal::unix::{SignalKind, signal},
    sync::oneshot,
    time::{sleep, timeout},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Window {
    close: Duration,
    drain: Duration,
}
impl Window {
    #[cfg(any(feature = "tools", test))]
    pub(crate) const DEV: Window = Window { close: Duration::ZERO, drain: Duration::from_secs(1) };

    pub(crate) fn read(get: impl Fn(&str) -> Option<String>) -> Result<Window, String> {
        let time = |name: &str, usual: u64| match get(name) {
            None => Ok(Duration::from_millis(usual)),
            Some(v) => v.parse().map(Duration::from_millis).map_err(|_| format!("{name} is `{v}`, and it takes a number of milliseconds")),
        };
        Ok(Window { close: time("SURFACE_CLOSE_MS", 5_000)?, drain: time("SURFACE_DRAIN_MS", 20_000)? })
    }
}

/// Serves until SIGTERM or Ctrl-C. It then says it is not ready and closes each connection after its answer, so a balancer sends people elsewhere. Once that window ends, streams end and what is under way has until the deadline.
pub async fn serve(s: &Surface, on: TcpListener, all: Router) -> io::Result<()> {
    together(std::slice::from_ref(s), on, all).await
}
pub(crate) async fn together(every: &[Surface], on: TcpListener, all: Router) -> io::Result<()> {
    until(asked(), every[0].window(), every, on, all).await
}

async fn until(
    asked: impl Future<Output = ()> + Send + 'static,
    window: Window,
    every: &[Surface],
    on: TcpListener,
    all: Router,
) -> io::Result<()> {
    let all = all.layer(from_fn_with_state(every[0].clone(), close_when_draining));
    let (every, (closed, closing)) = (every.to_vec(), oneshot::channel());
    let server = axum::serve(on, all)
        .with_graceful_shutdown(async move {
            asked.await;
            every.iter().for_each(Surface::drain);
            sleep(window.close).await;
            every.iter().for_each(Surface::stop);
            let _ = closed.send(());
        })
        .into_future();
    tokio::pin!(server);
    tokio::select! {
        biased;
        r = &mut server => r,
        _ = closing => timeout(window.drain, server).await.unwrap_or_else(|_| {
            eprintln!("stopped with requests still under way at the deadline");
            Ok(())
        }),
    }
}

async fn close_when_draining(State(s): State<Surface>, r: Request, next: Next) -> Response {
    let mut answer = next.run(r).await;
    if s.draining() {
        answer.headers_mut().insert(header::CONNECTION, HeaderValue::from_static("close"));
    }
    answer
}

async fn asked() {
    let interrupt = async {
        if tokio::signal::ctrl_c().await.is_err() {
            pending::<()>().await
        }
    };
    let terminate = async {
        match signal(SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => pending().await,
        }
    };
    tokio::select! { () = interrupt => {}, () = terminate => {} }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::tests::surface;
    use axum::routing::get;
    use std::{net::SocketAddr, sync::Arc};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        sync::Notify,
        task::JoinHandle,
        time::Instant,
    };

    struct Running {
        at: SocketAddr,
        surface: Surface,
        entered: Arc<Notify>,
        release: Arc<Notify>,
        ask: oneshot::Sender<()>,
        done: JoinHandle<io::Result<()>>,
    }
    async fn start(close: u64, drain: u64) -> Running {
        let (surface, entered, release) = (surface(), Arc::new(Notify::new()), Arc::new(Notify::new()));
        let on = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (at, (ask, asked)) = (on.local_addr().unwrap(), oneshot::channel());
        let (s, e, r) = (surface.clone(), entered.clone(), release.clone());
        let slow = get(async move || {
            e.notify_one();
            r.notified().await;
            "finished"
        });
        let stream = get({
            let s = s.clone();
            async move || {
                s.stopped().await;
                "ended"
            }
        });
        let all = Router::new().route("/slow", slow).route("/stream", stream).merge(s.health());
        let window = Window { close: Duration::from_millis(close), drain: Duration::from_millis(drain) };
        let done = tokio::spawn(async move { until(async { asked.await.unwrap() }, window, &[s], on, all).await });
        Running { at, surface, entered, release, ask, done }
    }
    async fn send(at: SocketAddr, path: &str) -> TcpStream {
        let mut c = TcpStream::connect(at).await.unwrap();
        c.write_all(format!("GET {path} HTTP/1.1\r\nhost: app.test\r\n\r\n").as_bytes()).await.unwrap();
        c
    }
    async fn heard(mut c: TcpStream) -> String {
        let mut all = String::new();
        timeout(Duration::from_secs(5), c.read_to_string(&mut all)).await.expect("the connection is closed").unwrap();
        all
    }
    async fn drained(s: &Surface) {
        while !s.draining() {
            sleep(Duration::from_millis(1)).await
        }
    }

    #[tokio::test]
    async fn while_it_drains_it_is_alive_but_not_ready_and_closes_each_connection() {
        let r = start(400, 5_000).await;
        let stream = send(r.at, "/stream").await;
        r.ask.send(()).unwrap();
        drained(&r.surface).await;
        let ready = heard(send(r.at, "/healthz/ready").await).await;
        assert!(ready.starts_with("HTTP/1.1 503") && ready.contains("connection: close"), "{ready}");
        let alive = heard(send(r.at, "/healthz/alive").await).await;
        assert!(alive.starts_with("HTTP/1.1 200"), "{alive}");
        assert!(!r.done.is_finished());
        assert!(heard(stream).await.ends_with("ended"));
        r.done.await.unwrap().unwrap();
    }
    #[tokio::test]
    async fn what_is_under_way_is_finished() {
        let r = start(0, 5_000).await;
        let slow = send(r.at, "/slow").await;
        r.entered.notified().await;
        r.ask.send(()).unwrap();
        r.surface.stopped().await;
        r.release.notify_one();
        assert!(heard(slow).await.ends_with("finished"));
        r.done.await.unwrap().unwrap();
    }
    #[tokio::test]
    async fn the_deadline_ends_what_never_finishes() {
        let r = start(0, 50).await;
        let _slow = send(r.at, "/slow").await;
        r.entered.notified().await;
        let from = Instant::now();
        r.ask.send(()).unwrap();
        r.done.await.unwrap().unwrap();
        assert!(from.elapsed() < Duration::from_secs(2));
    }
    #[test]
    fn a_window_that_is_not_a_number_is_refused() {
        assert!(Window::read(|_| Some("5s".into())).is_err());
        assert_eq!(Window::read(|_| Some("0".into())), Ok(Window { close: Duration::ZERO, drain: Duration::ZERO }));
    }
}
