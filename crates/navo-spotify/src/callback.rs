//! One-shot loopback HTTP listener for the OAuth redirect
//! (`http://127.0.0.1:{port}/callback`).

use navo_core::{Error, Result};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

pub const CALLBACK_PATH: &str = "/callback";

/// Outcome of the browser redirect.
#[derive(Debug, Clone, PartialEq)]
pub enum CallbackResult {
    Code(String),
    /// `error=` from Spotify (e.g. `access_denied`).
    Denied(String),
}

pub struct CallbackServer {
    pub redirect_uri: String,
    pub rx: oneshot::Receiver<CallbackResult>,
    task: JoinHandle<()>,
}

impl Drop for CallbackServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

const PAGE_OK: &str = "<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\"><title>navo</title>\
<style>body{font-family:system-ui,sans-serif;background:#121212;color:#e8e8e8;display:flex;\
align-items:center;justify-content:center;height:100vh;margin:0}div{text-align:center}\
h1{font-weight:500;color:#1ed760}</style></head><body><div><h1>Готово — можно вернуться в терминал</h1>\
<p>Эту вкладку можно закрыть.</p></div></body></html>";

const PAGE_DENIED: &str = "<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\"><title>navo</title>\
<style>body{font-family:system-ui,sans-serif;background:#121212;color:#e8e8e8;display:flex;\
align-items:center;justify-content:center;height:100vh;margin:0}</style></head><body>\
<div><h1>Вход отменён</h1><p>Вернитесь в терминал и попробуйте ещё раз.</p></div></body></html>";

impl CallbackServer {
    /// Bind `127.0.0.1:port` (0 = any free port) and wait for one redirect
    /// carrying `state`.
    pub async fn start(port: u16, state: String) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::AddrInUse {
                Error::other(format!(
                    "порт {port} занят — закройте другую копию navo или смените spotify.redirect_port"
                ))
            } else {
                Error::Io(e)
            }
        })?;
        let port = listener.local_addr()?.port();
        let redirect_uri = format!("http://127.0.0.1:{port}{CALLBACK_PATH}");
        let (tx, rx) = oneshot::channel();
        let task = tokio::spawn(serve(listener, state, tx));
        Ok(Self { redirect_uri, rx, task })
    }
}

async fn serve(listener: TcpListener, state: String, tx: oneshot::Sender<CallbackResult>) {
    loop {
        let Ok((mut sock, _)) = listener.accept().await else { continue };
        let Ok(Some(target)) = tokio::time::timeout(Duration::from_secs(10), read_target(&mut sock)).await
        else {
            continue;
        };
        match parse_callback(&target, &state) {
            Some(result) => {
                let page = if matches!(result, CallbackResult::Code(_)) { PAGE_OK } else { PAGE_DENIED };
                respond(&mut sock, "200 OK", page).await;
                let _ = tx.send(result);
                return;
            }
            None => respond(&mut sock, "404 Not Found", "").await,
        }
    }
}

/// Read the request line and return the request target (`/callback?…`).
async fn read_target(sock: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > 16 * 1024 {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let line = text.lines().next()?;
    let mut parts = line.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    parts.next().map(str::to_string)
}

/// `None` = not our redirect (favicon, wrong state…), keep listening.
pub fn parse_callback(target: &str, expected_state: &str) -> Option<CallbackResult> {
    let url = url::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != CALLBACK_PATH {
        return None;
    }
    let mut code = None;
    let mut error = None;
    let mut state = None;
    for (k, v) in url.query_pairs() {
        match &*k {
            "code" => code = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) {
        tracing::warn!("spotify: OAuth redirect with unexpected state ignored");
        return None;
    }
    match (code, error) {
        (_, Some(e)) => Some(CallbackResult::Denied(e)),
        (Some(c), None) if !c.is_empty() => Some(CallbackResult::Code(c)),
        _ => None,
    }
}

async fn respond(sock: &mut TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    let _ = sock.write_all(resp.as_bytes()).await;
    let _ = sock.shutdown().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse() {
        assert_eq!(
            parse_callback("/callback?code=abc&state=s1", "s1"),
            Some(CallbackResult::Code("abc".into()))
        );
        assert_eq!(parse_callback("/callback?code=abc&state=bad", "s1"), None);
        assert_eq!(parse_callback("/favicon.ico", "s1"), None);
        assert_eq!(
            parse_callback("/callback?error=access_denied&state=s1", "s1"),
            Some(CallbackResult::Denied("access_denied".into()))
        );
    }

    #[tokio::test]
    async fn end_to_end_redirect() {
        let mut srv = CallbackServer::start(0, "xyz".into()).await.unwrap();
        let base = srv.redirect_uri.clone();
        assert!(base.starts_with("http://127.0.0.1:") && base.ends_with("/callback"));
        let http = reqwest::Client::new();
        let stray = http.get(base.replace("/callback", "/favicon.ico")).send().await.unwrap();
        assert_eq!(stray.status(), 404);
        let resp = http.get(format!("{base}?code=C0DE&state=xyz")).send().await.unwrap();
        assert_eq!(resp.status(), 200);
        assert!(resp.text().await.unwrap().contains("Готово"));
        assert_eq!(srv.rx.try_recv().unwrap(), CallbackResult::Code("C0DE".into()));
    }
}
