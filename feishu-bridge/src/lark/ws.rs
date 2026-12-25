//! Feishu's long connection: events and card callbacks pushed over a
//! WebSocket the bridge opens, so the host needs no public address.
//!
//! Feishu is taken to hand each push to only one of an app's open
//! connections, so only one bridge runs per app (see `main`'s lock).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::{self, Message};
use tracing::{debug, info, warn};

use super::api::{Api, ClientConfig};
use super::frame::{Frame, HEADER_MESSAGE_ID, HEADER_TYPE, METHOD_CONTROL, METHOD_DATA};

/// Takes what Feishu pushes. It runs on the connection's own task, and
/// Feishu waits for the answer (three seconds for a card callback), so it
/// must return at once and queue anything slow.
pub trait Handler: Send + Sync + 'static {
    /// One event or callback, as the JSON Feishu sent. The value returned
    /// is the callback's answer (a toast, a new card); events take none.
    fn handle(&self, payload: &[u8]) -> Option<Value>;
}

const DEFAULT_PING: Duration = Duration::from_secs(120);
/// The longest wait between attempts that keep failing.
const MAX_RETRY: Duration = Duration::from_secs(60);
/// How long the parts of a cut-up payload wait for the rest.
const PARTS_TTL: Duration = Duration::from_secs(5);

/// Payloads that came cut up, by message id: when the first part came, and
/// the parts so far.
type Parts = HashMap<String, (Instant, Vec<Option<Vec<u8>>>)>;

/// Keeps a long connection open for good. After a connection that worked
/// it reconnects at once, so no message is missed in a gap; after each
/// attempt that failed it waits longer, up to a minute.
pub async fn run(api: Arc<Api>, handler: Arc<dyn Handler>) -> ! {
    let mut failures: u32 = 0;
    loop {
        let mut opened = false;
        match connect_once(&api, handler.as_ref(), &mut opened).await {
            Ok(()) => info!("long connection closed by Feishu"),
            Err(error) => warn!("long connection: {error:#}"),
        }
        failures = if opened { 0 } else { failures + 1 };
        let wait = match failures {
            0 => Duration::ZERO,
            n => Duration::from_secs(1 << n.min(6)).min(MAX_RETRY),
        };
        // Up to a second of spread, so a restart does not land in step.
        let clock = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let jitter = Duration::from_millis(u64::from(clock.subsec_millis()));
        tokio::time::sleep(wait + jitter).await;
    }
}

/// One connection, from asking for its address to its end. `opened` is set
/// once the WebSocket is up.
async fn connect_once(api: &Api, handler: &dyn Handler, opened: &mut bool) -> Result<()> {
    let endpoint = api.ws_endpoint().await?;
    let url = reqwest::Url::parse(&endpoint.url).context("long-connection URL")?;
    let service: i32 = url
        .query_pairs()
        .find(|(key, _)| key == "service_id")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);

    let (socket, _) = match tokio_tungstenite::connect_async(endpoint.url.as_str()).await {
        Ok(connected) => connected,
        Err(tungstenite::Error::Http(response)) => {
            let header = |name: &str| {
                response
                    .headers()
                    .get(name)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string()
            };
            bail!(
                "handshake refused: status {} {}",
                header("Handshake-Status"),
                header("Handshake-Msg")
            );
        }
        Err(error) => return Err(error).context("opening the long connection"),
    };
    *opened = true;
    info!("long connection open");
    let (mut sink, mut stream) = socket.split();

    let mut parts = Parts::new();
    let mut ping_every = interval_of(endpoint.client_config.ping_interval, DEFAULT_PING);
    let mut next_ping = tokio::time::Instant::now();
    let mut last_heard = Instant::now();

    loop {
        // Silence for two pings and a bit means the connection is gone.
        let silent_for = ping_every * 2 + Duration::from_secs(5);
        tokio::select! {
            _ = tokio::time::sleep_until(next_ping) => {
                sink.send(Message::Binary(Frame::ping(service).to_bytes().into())).await?;
                next_ping = tokio::time::Instant::now() + ping_every;
                if last_heard.elapsed() > silent_for {
                    bail!("no word from Feishu for {}s", last_heard.elapsed().as_secs());
                }
            }
            message = stream.next() => {
                let Some(message) = message else { return Ok(()) };
                last_heard = Instant::now();
                match message? {
                    Message::Binary(bytes) => {
                        let frame = match Frame::from_bytes(&bytes) {
                            Ok(frame) => frame,
                            Err(error) => { warn!("unreadable frame: {error}"); continue; }
                        };
                        if frame.method == METHOD_CONTROL {
                            if frame.header(HEADER_TYPE) == Some("pong")
                                && let Some(update) = frame.payload.as_deref().and_then(|p| serde_json::from_slice::<ClientConfig>(p).ok())
                            {
                                ping_every = interval_of(update.ping_interval, DEFAULT_PING);
                            }
                        } else if frame.method == METHOD_DATA
                            && let Some(answer) = take_data(frame, &mut parts, handler)
                        {
                            sink.send(Message::Binary(answer.to_bytes().into())).await?;
                        }
                    }
                    Message::Close(_) => return Ok(()),
                    _ => {}
                }
            }
        }
    }
}

fn interval_of(seconds: u64, default: Duration) -> Duration {
    if seconds == 0 {
        default
    } else {
        Duration::from_secs(seconds)
    }
}

/// Puts a payload back together, hands it over, and builds the answer
/// Feishu waits for. None while parts are still missing.
fn take_data(frame: Frame, parts: &mut Parts, handler: &dyn Handler) -> Option<Frame> {
    let started = Instant::now();
    parts.retain(|_, (since, _)| since.elapsed() < PARTS_TTL);
    let payload = if frame.parts() > 1 {
        let id = frame
            .header(HEADER_MESSAGE_ID)
            .unwrap_or_default()
            .to_string();
        let total = frame.parts();
        let entry = parts
            .entry(id.clone())
            .or_insert_with(|| (Instant::now(), vec![None; total]));
        if let Some(slot) = entry.1.get_mut(frame.part()) {
            *slot = frame.payload.clone();
        }
        if entry.1.iter().any(Option::is_none) {
            return None;
        }
        let (_, pieces) = parts.remove(&id)?;
        pieces.into_iter().flatten().flatten().collect()
    } else {
        frame.payload.clone().unwrap_or_default()
    };

    let kind = frame.header(HEADER_TYPE).unwrap_or_default();
    debug!("push of type {kind}, {} bytes", payload.len());
    let reply = match kind {
        "event" | "card" => handler.handle(&payload),
        _ => None,
    };
    let data =
        reply.map(|value| base64::engine::general_purpose::STANDARD.encode(value.to_string()));
    let body = json!({ "code": 200, "headers": {}, "data": data });
    Some(frame.answer(started.elapsed().as_millis(), body.to_string().into_bytes()))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::super::frame::{HEADER_SEQ, HEADER_SUM, Header};
    use super::*;

    #[derive(Default)]
    struct Recorder {
        seen: Mutex<Vec<Vec<u8>>>,
        answer: Option<Value>,
    }

    impl Handler for Recorder {
        fn handle(&self, payload: &[u8]) -> Option<Value> {
            self.seen.lock().unwrap().push(payload.to_vec());
            self.answer.clone()
        }
    }

    fn data_frame(payload: &[u8], sum: usize, seq: usize) -> Frame {
        Frame {
            method: METHOD_DATA,
            headers: vec![
                Header {
                    key: HEADER_TYPE.into(),
                    value: "event".into(),
                },
                Header {
                    key: HEADER_MESSAGE_ID.into(),
                    value: "m1".into(),
                },
                Header {
                    key: HEADER_SUM.into(),
                    value: sum.to_string(),
                },
                Header {
                    key: HEADER_SEQ.into(),
                    value: seq.to_string(),
                },
            ],
            payload: Some(payload.to_vec()),
            ..Default::default()
        }
    }

    fn reply_body(frame: &Frame) -> Value {
        serde_json::from_slice(frame.payload.as_deref().unwrap()).unwrap()
    }

    async fn next_frame(
        server: &mut tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
    ) -> Frame {
        loop {
            let message = tokio::time::timeout(Duration::from_secs(5), server.next())
                .await
                .expect("a frame in time")
                .expect("the client is still there")
                .unwrap();
            if let Message::Binary(bytes) = message {
                return Frame::from_bytes(&bytes).unwrap();
            }
        }
    }

    /// Answers every request with a long-connection endpoint pointing at
    /// `ws_port`, as Feishu's `/callback/ws/endpoint` does.
    async fn serve_endpoint(listener: tokio::net::TcpListener, ws_port: u16) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    let n = socket.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&request);
                    if let Some(end) = text.find("\r\n\r\n") {
                        let length = text[..end]
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let body = json!({
                    "code": 0,
                    "msg": "ok",
                    "data": {
                        "URL": format!("ws://127.0.0.1:{ws_port}/ws?device_id=d&service_id=5"),
                        "ClientConfig": { "PingInterval": 120 }
                    }
                })
                .to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
                let _ = socket.shutdown().await;
            });
        }
    }

    #[tokio::test]
    async fn connects_answers_and_comes_back_after_a_close() {
        use tokio::net::TcpListener;

        let ws_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws_port = ws_listener.local_addr().unwrap().port();
        let http_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let http_port = http_listener.local_addr().unwrap().port();
        tokio::spawn(serve_endpoint(http_listener, ws_port));

        let config = crate::config::Config {
            app_id: "cli_test".into(),
            app_secret: "secret".into(),
            owner_open_id: String::new(),
            domain: format!("http://127.0.0.1:{http_port}"),
            herdr_session: "flow".into(),
            default_dir: None,
            model: None,
            effort: None,
            ultracode: false,
        };
        let handler = Arc::new(Recorder::default());
        let client = tokio::spawn(run(Arc::new(Api::new(&config).unwrap()), handler.clone()));

        // The first connection: a ping at once, then a push and its answer.
        let accept = tokio::time::timeout(Duration::from_secs(5), ws_listener.accept());
        let (tcp, _) = accept.await.expect("connected").unwrap();
        let mut server = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let ping = next_frame(&mut server).await;
        assert_eq!(
            (ping.method, ping.service, ping.header(HEADER_TYPE)),
            (METHOD_CONTROL, 5, Some("ping"))
        );
        let push = data_frame(b"{\"x\":1}", 1, 0);
        server
            .send(Message::Binary(push.to_bytes().into()))
            .await
            .unwrap();
        let answer = next_frame(&mut server).await;
        assert_eq!(reply_body(&answer)["code"], 200);
        assert_eq!(
            handler.seen.lock().unwrap().as_slice(),
            &[b"{\"x\":1}".to_vec()]
        );

        // A pong with new timings is taken in; then Feishu closes.
        let pong = Frame {
            method: METHOD_CONTROL,
            service: 5,
            headers: vec![Header {
                key: HEADER_TYPE.into(),
                value: "pong".into(),
            }],
            payload: Some(br#"{"PingInterval":60}"#.to_vec()),
            ..Default::default()
        };
        server
            .send(Message::Binary(pong.to_bytes().into()))
            .await
            .unwrap();
        server.close(None).await.unwrap();

        // It is back within a couple of seconds, not after the server's interval.
        let accept = tokio::time::timeout(Duration::from_secs(3), ws_listener.accept());
        let (tcp, _) = accept.await.expect("reconnected promptly").unwrap();
        let mut server = tokio_tungstenite::accept_async(tcp).await.unwrap();
        assert_eq!(
            next_frame(&mut server).await.header(HEADER_TYPE),
            Some("ping")
        );
        client.abort();
    }

    #[test]
    fn answers_an_event_with_200_and_no_data() {
        let handler = Recorder::default();
        let mut parts = HashMap::new();
        let answer = take_data(data_frame(b"{\"a\":1}", 1, 0), &mut parts, &handler).unwrap();
        assert_eq!(
            handler.seen.lock().unwrap().as_slice(),
            &[b"{\"a\":1}".to_vec()]
        );
        let body = reply_body(&answer);
        assert_eq!(body["code"], 200);
        assert!(body["data"].is_null());
    }

    #[test]
    fn joins_a_cut_up_payload_in_order() {
        let handler = Recorder::default();
        let mut parts = HashMap::new();
        assert!(take_data(data_frame(b"world\"}", 2, 1), &mut parts, &handler).is_none());
        assert!(take_data(data_frame(b"{\"hello\":\"", 2, 0), &mut parts, &handler).is_some());
        assert_eq!(
            handler.seen.lock().unwrap()[0],
            b"{\"hello\":\"world\"}".to_vec()
        );
        assert!(parts.is_empty());
    }

    #[test]
    fn a_callback_answer_goes_back_as_base64() {
        let handler = Recorder {
            answer: Some(json!({ "toast": { "type": "info" } })),
            ..Default::default()
        };
        let mut parts = HashMap::new();
        let answer = take_data(data_frame(b"{}", 1, 0), &mut parts, &handler).unwrap();
        let data = reply_body(&answer)["data"].as_str().unwrap().to_string();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(data)
            .unwrap();
        let value: Value = serde_json::from_slice(&decoded).unwrap();
        assert_eq!(value["toast"]["type"], "info");
    }
}
