use std::time::Duration;
use surface::changes::{Changes, Source, topic};
use tokio::time::timeout;

async fn ready(c: &Changes) {
    let mut w = c.watch();
    while !c.hears() {
        timeout(Duration::from_secs(5), w.changed()).await.expect("backend becomes ready").unwrap();
    }
}

async fn wait_invalidated(c: &Changes, t: u64, since: surface::changes::Cursor) {
    let mut w = c.watch();
    w.borrow_and_update();
    timeout(Duration::from_secs(5), async {
        while c.untouched([t], since) {
            w.changed().await.unwrap();
        }
    })
    .await
    .expect("peer hears change in time");
}

async fn check_multi_copy<S: Source>(make_a: S, make_b: S, publish_on_a: impl AsyncFn(&[String])) {
    let (a, b) = (Changes::from(make_a), Changes::from(make_b));
    a.follow();
    b.follow();
    ready(&a).await;
    ready(&b).await;

    let before = b.cursor();
    let alpha = topic("alpha");
    let beta = topic("beta");
    assert!(b.untouched([alpha, beta], before));

    publish_on_a(&["alpha".into()]).await;
    wait_invalidated(&b, alpha, before).await;
    assert!(!b.untouched([alpha], before));
    assert!(b.untouched([beta], before));
    assert!(b.untouched([alpha], b.cursor()));
}

#[cfg(feature = "memory")]
#[tokio::test]
async fn memory_backend_propagates_changes_and_advances_floor() {
    let mem = surface_changes::Memory::new(4);
    let p = mem.clone();
    check_multi_copy(mem.clone(), mem.clone(), async |topics| {
        p.tell(topics);
    })
    .await;

    let c = Changes::from(mem.clone());
    c.follow();
    ready(&c).await;
    let old = c.cursor();
    for i in 0..8 {
        mem.tell([format!("k{i}")]);
    }
    wait_invalidated(&c, topic("k7"), old).await;
    assert!(!c.untouched([topic("never")], old), "cursor older than trimmed floor must not be trusted");
    assert!(c.untouched([topic("never")], c.cursor()));
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn postgres_backend_propagates_and_recovers_after_epoch_reset() {
    let Ok(url) = std::env::var("SURFACE_TEST_POSTGRES").or_else(|_| std::env::var("STOCK_DATABASE")) else {
        return;
    };
    let (client, conn) = tokio_postgres::connect(&url, surface_changes::postgres::NoTls).await.unwrap();
    tokio::spawn(conn);
    client
        .batch_execute(&format!("drop table if exists surface_changes, surface_epoch cascade; {}", surface_changes::postgres::SCHEMA))
        .await
        .unwrap();

    let a = surface_changes::Postgres::connect_no_tls(&url).unwrap().publish_on_changed(true);
    let b = surface_changes::Postgres::connect_no_tls(&url).unwrap();
    let writer = surface_changes::Postgres::connect_no_tls(&url).unwrap();
    check_multi_copy(a, b, async |topics| {
        writer.tell(topics).await.unwrap();
    })
    .await;

    let peer = Changes::from(surface_changes::Postgres::connect_no_tls(&url).unwrap());
    peer.follow();
    ready(&peer).await;
    let before_crash = peer.cursor();

    client.batch_execute("truncate surface_epoch, surface_changes; select pg_notify('surface_changes', '')").await.unwrap();
    wait_invalidated(&peer, topic("untouched"), before_crash).await;
    assert_ne!(peer.cursor().order, before_crash.order, "truncated unlogged epoch must mint a new order");
}

#[cfg(feature = "valkey")]
#[tokio::test]
async fn valkey_backend_propagates_trims_and_recovers_after_flush() {
    let Ok(url) = std::env::var("SURFACE_TEST_VALKEY") else {
        return;
    };
    let prefix = format!("test-{}", std::process::id());
    let cfg = surface_changes::ValkeyConfig::parse(&url).unwrap().prefix(&prefix).max_entries(4);
    let a = surface_changes::Valkey::from_config(cfg.clone(), surface_changes::valkey::NoTls);
    let b = surface_changes::Valkey::from_config(cfg.clone(), surface_changes::valkey::NoTls);
    let writer = surface_changes::Valkey::from_config(cfg.clone(), surface_changes::valkey::NoTls);

    check_multi_copy(a, b, async |topics| {
        writer.tell(topics).await.unwrap();
    })
    .await;

    let before_trim = {
        let snap = Changes::from(surface_changes::Valkey::from_config(cfg.clone(), surface_changes::valkey::NoTls));
        snap.follow();
        ready(&snap).await;
        snap.cursor()
    };
    for i in 0..8 {
        writer.tell(&[format!("t{i}")]).await.unwrap();
    }
    let late = Changes::from(surface_changes::Valkey::from_config(cfg, surface_changes::valkey::NoTls));
    late.follow();
    ready(&late).await;
    assert!(!late.untouched([topic("never")], before_trim), "trimmed floor must invalidate older cursor");
    assert!(late.untouched([topic("never")], late.cursor()));
}
