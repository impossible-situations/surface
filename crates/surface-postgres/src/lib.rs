//! Hears of changes from a table that is written in the same transaction as the change itself.
use futures_util::{future::poll_fn, pin_mut};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};
use surface::changes::{Batch, Source, Told};
use tokio::{
    sync::{Mutex, Notify},
    time::{Instant, sleep_until, timeout_at},
};
use tokio_postgres::{
    AsyncMessage, Client, Config, Error, NoTls, Socket,
    tls::{MakeTlsConnect, TlsConnect},
};

/// What an app's own migrations have to run. A change is announced with `select surface_changed('site/12', 'site/12/members')`.
pub const SCHEMA: &str = include_str!("schema.sql");

/// A transaction that has not finished may still announce a change with a place below ones already seen, so nothing is told past the oldest of those.
const NEXT: &str = "with now as materialized (select pg_current_snapshot() s)
select o.born, pg_snapshot_xmin(s)::text, pg_snapshot_xmax(s)::text, o.floor::text, c.at::text, c.topic, exists (select from surface_changes w where w.at >= pg_snapshot_xmin(s))
from now cross join surface_order o left join surface_changes c on o.born = $1 and c.at >= $2::text::xid8 and c.at < pg_snapshot_xmin(s)";

struct Line {
    client: Client,
    bell: Arc<Notify>,
    next: tokio_postgres::Statement,
}

/// Needs a connection of its own that is not through a transaction pooler, because it listens on it.
pub struct Postgres<T = NoTls> {
    config: Config,
    tls: T,
    line: Mutex<Option<Arc<Line>>>,
    ringing: AtomicBool,
    held: AtomicBool,
}
impl<T: MakeTlsConnect<Socket, Stream: Send, TlsConnect: Send + TlsConnect<Socket, Future: Send>> + Clone + Send + Sync + 'static>
    Postgres<T>
{
    pub fn new(url: &str, tls: T) -> Result<Postgres<T>, Error> {
        Ok(Postgres { config: url.parse()?, tls, line: Mutex::new(None), ringing: AtomicBool::new(false), held: AtomicBool::new(false) })
    }

    async fn line(&self) -> Result<Arc<Line>, Error> {
        let mut line = self.line.lock().await;
        if let Some(l) = line.as_ref().filter(|l| !l.client.is_closed()) {
            return Ok(l.clone());
        }
        let (client, on) = self.config.connect(self.tls.clone()).await?;
        let bell = Arc::new(Notify::new());
        let (rung, own) = (bell.clone(), Arc::new(std::sync::atomic::AtomicI32::new(0)));
        let mine = own.clone();
        tokio::spawn(async move {
            pin_mut!(on);
            while let Some(Ok(m)) = poll_fn(|cx| on.poll_message(cx)).await {
                if let AsyncMessage::Notification(n) = m
                    && n.process_id() != mine.load(Relaxed)
                {
                    rung.notify_one()
                }
            }
            rung.notify_one();
        });
        own.store(client.query_one("select pg_backend_pid()", &[]).await?.get(0), Relaxed);
        client.batch_execute("listen surface_changes").await?;
        let l = Arc::new(Line { next: client.prepare(NEXT).await?, client, bell });
        *line = Some(l.clone());
        Ok(l)
    }

    async fn after(&self, l: &Line, order: u64, at: u64) -> Result<Batch, Error> {
        let rows = l.client.query(&l.next, &[&(order as i64), &at.to_string()]).await?;
        let n = |i: usize| rows.first().and_then(|r| r.get::<_, &str>(i).parse().ok()).unwrap_or(0);
        self.held.store(rows.first().is_some_and(|r| r.get(6)), Relaxed);
        Ok(Batch {
            order: rows.first().map_or(0, |r| r.get::<_, i64>(0) as u64),
            upto: n(1),
            head: n(2),
            from: n(3),
            topics: rows
                .iter()
                .filter_map(|r| Some((r.get::<_, Option<&str>>(5)?.to_string(), r.get::<_, &str>(4).parse().ok()?)))
                .collect(),
        })
    }

    async fn wait(&self, order: u64, at: u64, wait: Duration) -> Result<Batch, Error> {
        let l = self.line().await?;
        let until = Instant::now() + wait;
        loop {
            // Notifying takes a lock that every commit in the database waits for, so it is never part of the transaction that made the change.
            if self.ringing.swap(false, Relaxed) {
                l.client.execute("select pg_notify('surface_changes', '')", &[]).await?;
            }
            let b = self.after(&l, order, at).await?;
            if b.order != order || !b.topics.is_empty() || Instant::now() >= until {
                return Ok(b);
            }
            let next = if self.held.load(Relaxed) { until.min(Instant::now() + SOON) } else { until };
            let _ = timeout_at(next, l.bell.notified()).await;
            sleep_until(Instant::now() + GATHER).await;
        }
    }
}
/// How soon to look again for a change that is waiting on an older transaction.
const SOON: Duration = Duration::from_millis(20);
/// Changes that come together are read together.
const GATHER: Duration = Duration::from_millis(2);

impl<T: MakeTlsConnect<Socket, Stream: Send, TlsConnect: Send + TlsConnect<Socket, Future: Send>> + Clone + Send + Sync + 'static> Source
    for Postgres<T>
{
    fn next(&self, order: u64, at: u64, wait: Duration) -> Told<'_> {
        Box::pin(async move {
            self.wait(order, at, wait).await.map_err(|e| std::error::Error::source(&e).map_or(e.to_string(), |s| format!("{e}: {s}")))
        })
    }
    fn ring(&self) {
        self.ringing.store(true, Relaxed)
    }
}
