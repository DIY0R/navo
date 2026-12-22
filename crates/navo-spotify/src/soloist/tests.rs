//! Soloist protocol against a fake WebSocket server.

use super::*;
use crate::store::MemoryStore;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

/// Fake Soloist: sends `greeting` on connect, forwards received JSON to
/// `rx_cmds`, sends whatever arrives on the returned sender.
async fn fake_soloist(
    greeting: Vec<Value>,
) -> (u16, mpsc::UnboundedReceiver<Value>, mpsc::UnboundedSender<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<Value>();
    tokio::spawn(async move {
        let (sock, _) = listener.accept().await.unwrap();
        let ws = tokio_tungstenite::accept_async(sock).await.unwrap();
        let (mut sink, mut stream) = ws.split();
        for g in greeting {
            sink.send(Message::text(g.to_string())).await.unwrap();
        }
        loop {
            tokio::select! {
                m = stream.next() => match m {
                    Some(Ok(Message::Text(t))) => {
                        let v: Value = serde_json::from_str(t.as_str()).unwrap();
                        let name = v["command"].as_str().unwrap_or("").to_string();
                        let _ = cmd_tx.send(v);
                        let _ = sink.send(Message::text(json!({"type":"command_result","command":name}).to_string())).await;
                    }
                    _ => break,
                },
                e = ev_rx.recv() => match e {
                    Some(v) => { let _ = sink.send(Message::text(v.to_string())).await; }
                    None => break,
                }
            }
        }
    });
    (port, cmd_rx, ev_tx)
}

fn settings() -> SoloistSettings {
    let dir = std::env::temp_dir().join(format!("navo-soloist-test-{}", std::process::id()));
    SoloistSettings {
        configured_path: None,
        default_dir: dir.clone(),
        data_dir: dir.join("data"),
        cache_dir: dir.join("cache"),
        device_name: "navo".into(),
        initial_volume: None,
    }
}

async fn next_cmd(rx: &mut mpsc::UnboundedReceiver<Value>) -> Value {
    tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.expect("command timeout").expect("closed")
}

async fn next_event(rx: &mut broadcast::Receiver<ExternalEvent>) -> ExternalEvent {
    loop {
        let ev =
            tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.expect("event timeout").unwrap();
        if !matches!(ev, ExternalEvent::Position(_)) {
            return ev;
        }
    }
}

fn track_changed(uri: &str, dur: u64) -> Value {
    json!({"type":"track_changed","item":{"uri":uri,"entity_type":"track",
        "decorations":{"identity":{"name":"x"},"playback":{"duration_ms":dur,"content_ratings":[]}}}})
}

#[tokio::test]
async fn play_seek_and_end_over_websocket() {
    let (port, mut cmds, events) = fake_soloist(vec![
        json!({"type":"auth_state","logged_in":true,"is_active":false,"device_name":"navo"}),
    ])
    .await;
    let mgr = SoloistManager::new(settings(), Arc::new(MemoryStore::default()));
    mgr.attach(port).await;
    mgr.ensure_ready().await.unwrap();
    assert!(
        matches!(mgr.status(), SoloistStatus::Missing { .. })
            || matches!(mgr.status(), SoloistStatus::NeedsKey { .. })
    );

    let pb = mgr.playback("spotify:track:aaa".into());
    let mut evs = pb.subscribe();
    pb.play(Duration::from_secs(30)).await.unwrap();
    assert_eq!(next_cmd(&mut cmds).await["command"], "activate");
    let play = next_cmd(&mut cmds).await;
    assert_eq!(play, json!({"type":"command","command":"play","uri":"spotify:track:aaa"}));

    events.send(json!({"type":"device_changed","is_active":true,"device_name":"navo"})).unwrap();
    events.send(track_changed("spotify:track:aaa", 200_000)).unwrap();
    // pending seek goes out once our track is current
    assert_eq!(next_cmd(&mut cmds).await, json!({"type":"command","command":"seek","position_ms":30000}));
    events.send(json!({"type":"position_sync","position":{"position_ms":30000,"timestamp_ms":protocol::now_ms(),"speed":1.0}})).unwrap();
    events.send(json!({"type":"playback_changed","status":"playing"})).unwrap();
    assert!(
        matches!(next_event(&mut evs).await, ExternalEvent::Playing { position } if position >= Duration::from_secs(30))
    );

    pb.set_volume(0.42).await.unwrap();
    assert_eq!(next_cmd(&mut cmds).await, json!({"type":"command","command":"set_volume","volume":42}));
    pb.pause().await.unwrap();
    assert_eq!(next_cmd(&mut cmds).await["command"], "pause");
    pb.resume().await.unwrap();
    assert_eq!(next_cmd(&mut cmds).await, json!({"type":"command","command":"play"}));
    pb.seek(Duration::from_millis(1500)).await.unwrap();
    assert_eq!(next_cmd(&mut cmds).await["position_ms"], 1500);

    // autoplay moved to another track → Ended, and navo pauses Soloist
    events.send(track_changed("spotify:track:bbb", 100_000)).unwrap();
    assert_eq!(next_event(&mut evs).await, ExternalEvent::Ended);
    assert_eq!(next_cmd(&mut cmds).await["command"], "pause");

    // a new handle takes over; the old one no longer sends anything
    let pb2 = mgr.playback("spotify:track:ccc".into());
    pb2.play(Duration::ZERO).await.unwrap();
    assert_eq!(next_cmd(&mut cmds).await["uri"], "spotify:track:ccc");
    pb.pause().await.unwrap();
    pb2.stop().await.unwrap();
    assert_eq!(next_cmd(&mut cmds).await["command"], "pause");
    assert!(tokio::time::timeout(Duration::from_millis(200), cmds.recv()).await.is_err());
}

#[tokio::test]
async fn not_paired_needs_setup_then_pairs() {
    let (port, _cmds, events) = fake_soloist(vec![
        json!({"type":"auth_state","logged_in":false,"is_active":false,"device_name":"navo"}),
    ])
    .await;
    let mgr = SoloistManager::new(settings(), Arc::new(MemoryStore::default()));
    mgr.attach(port).await;
    match mgr.ensure_ready().await {
        Err(Error::NeedsSetup(m)) => assert!(m.contains("«navo»")),
        other => panic!("{other:?}"),
    }
    let waiter = {
        let mgr = mgr.clone();
        tokio::spawn(async move { mgr.wait_paired(Duration::from_secs(5)).await })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    events.send(json!({"type":"auth_state","logged_in":true,"is_active":true,"device_name":"navo"})).unwrap();
    waiter.await.unwrap().unwrap();
}

/// Spawns a fake `soloist` shell script that logs the port of a fake ws server.
#[cfg(unix)]
#[tokio::test]
async fn spawns_process_and_reads_port_from_log() {
    use std::os::unix::fs::PermissionsExt;
    let (port, mut cmds, _events) =
        fake_soloist(vec![json!({"type":"auth_state","logged_in":true,"is_active":true})]).await;
    let mut s = settings();
    s.default_dir = s.default_dir.join("spawn");
    std::fs::create_dir_all(&s.default_dir).unwrap();
    let exe = s.default_dir.join(process::exe_name());
    let args_file = s.default_dir.join("args.txt");
    std::fs::write(
        &exe,
        format!(
            "#!/bin/sh\nprintf '%s ' \"$@\" > '{}'\necho '10:00:00.000 I [/f:1] api: websocket server listening on 127.0.0.1:{port}'\nexec sleep 30\n",
            args_file.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let store = Arc::new(MemoryStore::default());
    store.set(crate::store::SOLOIST_KEY, "KEY123").unwrap();
    let mgr = SoloistManager::new(s.clone(), store);
    mgr.ensure_ready().await.unwrap();
    assert!(mgr.pid().is_some());
    assert!(matches!(mgr.status(), SoloistStatus::Ready { .. }));
    let args = std::fs::read_to_string(&args_file).unwrap();
    assert!(args.contains("-n navo -k KEY123"), "{args}");
    assert!(args.contains("-w 127.0.0.1:0"));
    let pb = mgr.playback("spotify:track:zzz".into());
    pb.play(Duration::ZERO).await.unwrap();
    assert_eq!(next_cmd(&mut cmds).await["uri"], "spotify:track:zzz");
    mgr.shutdown().await;
    assert!(mgr.pid().is_none());
    let _ = std::fs::remove_dir_all(&s.default_dir);
}

#[tokio::test]
async fn missing_binary_and_key_need_setup() {
    let mut s = settings();
    s.default_dir = s.default_dir.join("empty");
    let mgr = SoloistManager::new(s.clone(), Arc::new(MemoryStore::default()));
    assert!(matches!(mgr.status(), SoloistStatus::Missing { .. }));
    // where Spotify ships no Soloist (Intel Macs) the message says so instead
    let missing = |m: &str| match process::platform_note() {
        Some(note) => m == note,
        None => m.contains(process::exe_name()),
    };
    assert!(matches!(mgr.ensure_ready().await, Err(Error::NeedsSetup(m)) if missing(&m)));
    std::fs::create_dir_all(&s.default_dir).unwrap();
    std::fs::write(s.default_dir.join(process::exe_name()), b"").unwrap();
    assert!(matches!(mgr.status(), SoloistStatus::NeedsKey { .. }));
    assert!(matches!(mgr.ensure_ready().await, Err(Error::NeedsSetup(m)) if m.contains("API-ключ")));
    let _ = std::fs::remove_dir_all(&s.default_dir);
}
