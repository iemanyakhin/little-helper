//! `Daemon::follow` resumes after a broken connection without gaps or duplicates
//! (desktop-app "Main window chat": reconnect after a daemon restart).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use lh_client::{Backoff, Daemon, StreamItem, follow_with};
use lh_proto::EventKind;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// A TCP proxy whose connections can all be cut at once (a daemon restart, as clients see it).
struct Proxy {
    addr: std::net::SocketAddr,
    conns: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl Proxy {
    async fn start(target: std::net::SocketAddr) -> Proxy {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let conns: Arc<Mutex<Vec<JoinHandle<()>>>> = Default::default();
        let c = conns.clone();
        tokio::spawn(async move {
            while let Ok((mut inbound, _)) = l.accept().await {
                let h = tokio::spawn(async move {
                    if let Ok(mut out) = TcpStream::connect(target).await {
                        let _ = tokio::io::copy_bidirectional(&mut inbound, &mut out).await;
                    }
                });
                c.lock().unwrap().push(h);
            }
        });
        Proxy { addr, conns }
    }

    fn cut(&self) {
        for h in self.conns.lock().unwrap().drain(..) {
            h.abort();
        }
    }
}

async fn next(s: &mut futures::stream::BoxStream<'static, StreamItem>) -> StreamItem {
    tokio::time::timeout(Duration::from_secs(5), s.next())
        .await
        .expect("no stream item within 5 s")
        .expect("stream ended")
}

/// Committed seqs until the turn answering the latest message finished.
async fn until_finished(s: &mut futures::stream::BoxStream<'static, StreamItem>) -> Vec<u64> {
    let mut seqs = Vec::new();
    loop {
        if let StreamItem::Event(e) = next(s).await {
            seqs.push(e.seq);
            if matches!(e.kind, EventKind::TurnFinished { .. }) {
                return seqs;
            }
        }
    }
}

#[tokio::test]
async fn follow_resumes_without_duplicates() {
    let home = tempfile::tempdir().unwrap();
    let d = lhd::testing::spawn(home.path(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let proxy = Proxy::start(d.addr).await;
    let direct = Daemon::new(&d.base(), Some(d.token.clone()));
    let via = Daemon::new(&format!("http://{}", proxy.addr), Some(d.token.clone()));
    let t = direct.create_thread(None).await.unwrap();
    let backoff = Backoff {
        first: Duration::from_millis(20),
        max: Duration::from_millis(100),
    };
    let mut s = follow_with(via, t.id.clone(), 0, backoff);
    direct.post_message(&t.id, "one", None).await.unwrap();
    let mut seen = until_finished(&mut s).await;

    proxy.cut();
    // committed while the client is disconnected
    direct.post_message(&t.id, "two", None).await.unwrap();
    let mut reconnecting = false;
    loop {
        match next(&mut s).await {
            StreamItem::Reconnecting { .. } => reconnecting = true,
            StreamItem::Event(e) => {
                seen.push(e.seq);
                if matches!(e.kind, EventKind::TurnFinished { .. }) && seen.len() > 5 {
                    break;
                }
            }
            StreamItem::Delta(_) => {}
        }
    }
    assert!(reconnecting, "the cut was not noticed");
    let all: Vec<u64> = direct
        .events(&t.id, 0)
        .await
        .unwrap()
        .iter()
        .map(|e| e.seq)
        .collect();
    assert_eq!(seen, all, "every committed event exactly once, in order");
}

#[tokio::test]
async fn api_errors_and_not_running() {
    let home = tempfile::tempdir().unwrap();
    let d = lhd::testing::spawn(home.path(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let c = Daemon::new(&d.base(), Some(d.token.clone()));
    assert_eq!(c.health().await.unwrap().status, "ok");
    match c.thread("nope").await {
        Err(lh_client::Error::Api(e)) => assert_eq!(e.error.code, "not_found"),
        other => panic!("{other:?}"),
    }
    let no_token = Daemon::new(&d.base(), None);
    assert!(matches!(
        no_token.threads().await,
        Err(lh_client::Error::Api(_))
    ));
    let dead = Daemon::new("http://127.0.0.1:9", None);
    assert_eq!(
        dead.health().await.unwrap_err(),
        lh_client::Error::NotRunning
    );
}
