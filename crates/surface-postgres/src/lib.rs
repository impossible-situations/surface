use futures_util::{future::poll_fn, pin_mut};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};
use surface::changes::{Batch, Source, Told};
use tokio::{
    sync::{Mutex, Notify},
    time::{Instant, sleep_until, timeout_at},
};
pub use tokio_postgres::NoTls;
use tokio_postgres::{
    AsyncMessage, Client, Config, Error, Socket, Statement,
    tls::{MakeTlsConnect, TlsConnect},
};

pub const SCHEMA: &str = include_str!("schema.sql");

const NEXT: &str = "with now as materialized (select pg_current_snapshot() s),
recent as (
  select distinct on (c.topic) c.topic, c.at::text as at
  from now cross join surface_order o
  join surface_changes c on o.born = $1 and c.at >= $2::text::xid8 and c.at < pg_snapshot_xmin(s)
  order by c.topic, c.at desc
),
pending as (select exists (select from now, surface_changes w where w.at >= pg_snapshot_xmin(s)) as held)
select o.born, pg_snapshot_xmin(s)::text, pg_snapshot_xmax(s)::text, o.floor::text, r.at, r.topic, p.held
from now cross join surface_order o cross join pending p left join recent r on true";

const SOON: Duration = Duration::from_millis(20);
const GATHER: Duration = Duration::from_millis(2);

struct Line {
    client: Client,
    bell: Arc<Notify>,
    next: Statement,
    poisoned: AtomicBool,
}

struct InFlight<'a>(&'a Line, bool);
impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        if self.1 {
            self.0.poisoned.store(true, Relaxed);
        }
    }
}

pub struct Postgres<T = NoTls> {
    config: Config,
    tls: T,
    line: Mutex<Option<Arc<Line>>>,
    ring_want: AtomicU64,
    ring_sent: AtomicU64,
    held: AtomicBool,
}
impl<T: MakeTlsConnect<Socket, Stream: Send, TlsConnect: Send + TlsConnect<Socket, Future: Send>> + Clone + Send + Sync + 'static>
    Postgres<T>
{
    pub fn new(url: &str, tls: T) -> Result<Postgres<T>, Error> {
        let mut config: Config = url.parse()?;
        config.connect_timeout(Duration::from_secs(5));
        config.keepalives(true);
        Ok(Postgres::from_config(config, tls))
    }
    pub fn from_config(config: Config, tls: T) -> Postgres<T> {
        Postgres {
            config,
            tls,
            line: Mutex::new(None),
            ring_want: AtomicU64::new(0),
            ring_sent: AtomicU64::new(0),
            held: AtomicBool::new(false),
        }
    }

    async fn line(&self) -> Result<Arc<Line>, Error> {
        let mut line = self.line.lock().await;
        if let Some(l) = line.as_ref().filter(|l| !l.client.is_closed() && !l.poisoned.load(Relaxed)) {
            return Ok(l.clone());
        }
        let (client, on) = self.config.connect(self.tls.clone()).await?;
        let bell = Arc::new(Notify::new());
        let (rung, own) = (bell.clone(), Arc::new(AtomicI32::new(0)));
        let mine = own.clone();
        tokio::spawn(async move {
            pin_mut!(on);
            loop {
                match poll_fn(|cx| on.poll_message(cx)).await {
                    Some(Ok(AsyncMessage::Notification(n))) if n.process_id() != mine.load(Relaxed) => rung.notify_one(),
                    Some(Ok(_)) => {}
                    Some(Err(e)) => {
                        eprintln!("postgres change listener closed: {e}");
                        break;
                    }
                    None => break,
                }
            }
            rung.notify_one();
        });
        own.store(client.query_one("select pg_backend_pid()", &[]).await?.get(0), Relaxed);
        client.batch_execute("listen surface_changes").await?;
        let l = Arc::new(Line { next: client.prepare(NEXT).await?, client, bell, poisoned: AtomicBool::new(false) });
        *line = Some(l.clone());
        Ok(l)
    }

    async fn reset_line(&self, bad: &Arc<Line>) {
        let mut line = self.line.lock().await;
        if line.as_ref().is_some_and(|l| Arc::ptr_eq(l, bad)) {
            *line = None;
        }
    }

    async fn after(&self, l: &Line, order: u64, at: u64) -> Result<Batch, String> {
        let rows = l.client.query(&l.next, &[&(order as i64), &at.to_string()]).await.map_err(err_text)?;
        let Some(first) = rows.first() else {
            return Err("surface_order has no row; run surface_postgres::SCHEMA".into());
        };
        let num = |i: usize| -> Result<u64, String> { first.get::<_, &str>(i).parse().map_err(|_| format!("invalid xid8 in column {i}")) };
        self.held.store(first.get(6), Relaxed);
        let mut topics = Vec::new();
        for r in &rows {
            if let (Some(topic), Some(at_s)) = (r.get::<_, Option<&str>>(5), r.get::<_, Option<&str>>(4)) {
                let at_n = at_s.parse().map_err(|_| format!("invalid change xid8 `{at_s}`"))?;
                topics.push((topic.to_string(), at_n));
            }
        }
        Ok(Batch { order: first.get::<_, i64>(0) as u64, upto: num(1)?, head: num(2)?, from: num(3)?, topics })
    }

    async fn wait(&self, order: u64, at: u64, wait: Duration) -> Result<Batch, String> {
        let l = self.line().await.map_err(err_text)?;
        let until = Instant::now() + wait;
        loop {
            let want = self.ring_want.load(Relaxed);
            if want > self.ring_sent.load(Relaxed) {
                let mut guard = InFlight(&l, true);
                let res = l.client.execute("select pg_notify('surface_changes', '')", &[]).await;
                guard.1 = false;
                if let Err(e) = res {
                    self.reset_line(&l).await;
                    return Err(err_text(e));
                }
                self.ring_sent.fetch_max(want, Relaxed);
            }
            let b = {
                let mut guard = InFlight(&l, true);
                let res = self.after(&l, order, at).await;
                guard.1 = false;
                match res {
                    Ok(b) => b,
                    Err(e) => {
                        self.reset_line(&l).await;
                        return Err(e);
                    }
                }
            };
            if b.order != order || !b.topics.is_empty() || Instant::now() >= until {
                return Ok(b);
            }
            let next = if self.held.load(Relaxed) { until.min(Instant::now() + SOON) } else { until };
            if timeout_at(next, l.bell.notified()).await.is_ok() {
                sleep_until(Instant::now() + GATHER).await;
            }
        }
    }
}

impl Postgres<NoTls> {
    pub fn connect_no_tls(url: &str) -> Result<Postgres<NoTls>, Error> {
        Postgres::new(url, NoTls)
    }
}

fn err_text(e: Error) -> String {
    std::error::Error::source(&e).map_or_else(|| e.to_string(), |s| format!("{e}: {s}"))
}

impl<T: MakeTlsConnect<Socket, Stream: Send, TlsConnect: Send + TlsConnect<Socket, Future: Send>> + Clone + Send + Sync + 'static> Source
    for Postgres<T>
{
    fn next(&self, order: u64, at: u64, wait: Duration) -> Told<'_> {
        Box::pin(async move { self.wait(order, at, wait).await })
    }
    fn ring(&self) {
        self.ring_want.fetch_add(1, Relaxed);
    }
}
