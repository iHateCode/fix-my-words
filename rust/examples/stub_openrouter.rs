//! Local OpenRouter stand-in server for tests and screen verification.
//! Listens on `127.0.0.1` only. Can be run as a binary or included from `tests/openrouter.rs`.

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

/// The answer of `/models`. One model has no thinking setting, one must think, and none has "none".
#[allow(dead_code)]
pub const MODELS_JSON: &str = r#"{"data":[
{"id":"openai/gpt-6-luna","name":"OpenAI: GPT-6 Luna","reasoning":{"supported_efforts":["high","medium","low","none"]}},
{"id":"google/gemini-3.8-flash","name":"Google: Gemini 3.8 Flash","reasoning":{"supported_efforts":["high","medium","low"],"mandatory":true}},
{"id":"example/plain","name":"Example: Plain","reasoning":null}
]}"#;

const AI_STREAMS_JSON: &str = include_str!("../../shared/tests/ai-streams.json");

#[allow(dead_code)] // read when included from tests/openrouter.rs
#[derive(Clone)]
pub struct Received {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

pub struct Stub {
    port: u16,
    requests: Arc<Mutex<Vec<Received>>>,
    shutdown: Option<watch::Sender<bool>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Stub {
    /// The base address for one route: `"http://127.0.0.1:<port>/<route>/api/v1"`.
    #[allow(dead_code)]
    pub fn base(&self, route: &str) -> String {
        format!("http://127.0.0.1:{}/{route}/api/v1", self.port)
    }

    /// Every request received so far, in order.
    #[allow(dead_code)]
    pub fn requests(&self) -> Vec<Received> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(true);
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Clone)]
struct StreamCase {
    status: u16,
    lines: Option<Vec<String>>,
    body: Option<String>,
}

#[derive(Deserialize)]
struct AiStreamsFile {
    stream_cases: Vec<StreamCaseEntry>,
}

#[derive(Deserialize)]
struct StreamCaseEntry {
    id: String,
    input: StreamCaseInput,
}

#[derive(Deserialize)]
struct StreamCaseInput {
    status: u16,
    lines: Option<Vec<String>>,
    body: Option<String>,
}

fn load_cases() -> HashMap<String, StreamCase> {
    let parsed: AiStreamsFile =
        serde_json::from_str(AI_STREAMS_JSON).expect("ai-streams.json is valid JSON");
    parsed
        .stream_cases
        .into_iter()
        .map(|entry| {
            (
                entry.id,
                StreamCase {
                    status: entry.input.status,
                    lines: entry.input.lines,
                    body: entry.input.body,
                },
            )
        })
        .collect()
}

/// Listens on `127.0.0.1` only, on its own thread. Port 0 picks a free one.
pub fn start(port: u16, delay: Duration) -> Stub {
    let std_listener =
        std::net::TcpListener::bind(("127.0.0.1", port)).expect("failed to bind 127.0.0.1");
    std_listener
        .set_nonblocking(true)
        .expect("failed to set listener nonblocking");
    let actual_port = std_listener
        .local_addr()
        .expect("listener has local addr")
        .port();

    let requests = Arc::new(Mutex::new(Vec::new()));
    let cases = Arc::new(load_cases());
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let requests_bg = Arc::clone(&requests);
    let thread = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime builds");
        rt.block_on(serve(
            std_listener,
            actual_port,
            delay,
            cases,
            requests_bg,
            shutdown_rx,
        ));
    });

    Stub {
        port: actual_port,
        requests,
        shutdown: Some(shutdown_tx),
        thread: Some(thread),
    }
}

async fn serve(
    std_listener: std::net::TcpListener,
    port: u16,
    delay: Duration,
    cases: Arc<HashMap<String, StreamCase>>,
    requests: Arc<Mutex<Vec<Received>>>,
    mut shutdown: watch::Receiver<bool>,
) {
    let listener = TcpListener::from_std(std_listener).expect("tokio TcpListener from std");
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else { break };
                let cases = Arc::clone(&cases);
                let requests = Arc::clone(&requests);
                let conn_shutdown = shutdown.clone();
                tokio::spawn(async move {
                    let _ = handle_connection(stream, port, delay, cases, requests, conn_shutdown).await;
                });
            }
        }
    }
}

async fn handle_connection(
    stream: TcpStream,
    port: u16,
    delay: Duration,
    cases: Arc<HashMap<String, StreamCase>>,
    requests: Arc<Mutex<Vec<Received>>>,
    mut shutdown: watch::Receiver<bool>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream);
    let Some(req) = read_http_request(&mut reader).await? else {
        return Ok(());
    };

    let route = req
        .path
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or("")
        .to_string();
    let page = req.path.rsplit('/').next().unwrap_or("").to_string();
    let req_body = req.body.clone();
    requests.lock().unwrap().push(req);

    let mut stream = reader.into_inner();
    match route.as_str() {
        "silent" => {
            if !*shutdown.borrow() {
                let _ = shutdown.changed().await;
            }
            Ok(())
        }
        "redirect" => {
            let response = format!(
                "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:{port}/echo/api/v1/chat/completions\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(response.as_bytes()).await?;
            stream.flush().await
        }
        // `/status-401/api/v1/key` answers 401, and so on; any other route answers 200.
        other if matches!(page.as_str(), "key" | "models") => {
            tokio::time::sleep(delay).await;
            let status = other.strip_prefix("status-");
            let status = status.and_then(|code| code.parse().ok()).unwrap_or(200);
            let body = match (status, page.as_str()) {
                (200, "models") if other == "broken" => "{\"data\":[{}]}",
                (200, "models") => MODELS_JSON,
                (200, _) => "{\"data\":{}}",
                _ => "{\"error\":{\"message\":\"no\"}}",
            };
            let response = format!(
                "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                status_reason(status),
                body.len()
            );
            stream.write_all(response.as_bytes()).await?;
            stream.flush().await
        }
        "echo" => {
            let fixed = extract_user_text(&req_body).replace("teh", "the");
            let piece_json = serde_json::json!({
                "choices": [{
                    "delta": { "content": fixed },
                    "finish_reason": null
                }]
            });
            let stop_json = serde_json::json!({
                "choices": [{
                    "delta": {},
                    "finish_reason": "stop"
                }]
            });
            let lines = vec![
                format!("data: {piece_json}"),
                format!("data: {stop_json}"),
                "data: [DONE]".to_string(),
            ];
            write_sse(&mut stream, &lines, delay).await
        }
        other => {
            let Some(case) = cases.get(other) else {
                let response =
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                stream.write_all(response.as_bytes()).await?;
                return stream.flush().await;
            };
            if case.status == 200
                && let Some(lines) = &case.lines
            {
                write_sse(&mut stream, lines, delay).await
            } else {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let body = case.body.as_deref().unwrap_or("");
                let reason = status_reason(case.status);
                let header = format!(
                    "HTTP/1.1 {} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    case.status,
                    body.len()
                );
                stream.write_all(header.as_bytes()).await?;
                stream.write_all(body.as_bytes()).await?;
                stream.flush().await
            }
        }
    }
}

async fn write_sse(
    stream: &mut TcpStream,
    lines: &[String],
    delay: Duration,
) -> std::io::Result<()> {
    let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
    stream.write_all(header.as_bytes()).await?;
    stream.flush().await?;
    for line in lines {
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        stream.write_all(line.as_bytes()).await?;
        stream.write_all(b"\n\n").await?;
        stream.flush().await?;
    }
    Ok(())
}

async fn read_http_request(reader: &mut BufReader<TcpStream>) -> std::io::Result<Option<Received>> {
    let mut request_line = String::new();
    let n = reader.read_line(&mut request_line).await?;
    if n == 0 {
        return Ok(None);
    }
    let mut parts = request_line
        .trim_end_matches(['\r', '\n'])
        .split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();

    let mut headers = Vec::new();
    let mut content_length: Option<usize> = None;
    let mut chunked = false;

    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).await?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            let name = name.trim().to_string();
            let value = value.trim().to_string();
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.parse().ok();
            } else if name.eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
            headers.push((name, value));
        }
    }

    let body_bytes = if chunked {
        read_chunked_body(reader).await?
    } else if let Some(len) = content_length {
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).await?;
        buf
    } else {
        Vec::new()
    };

    Ok(Some(Received {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body_bytes).into_owned(),
    }))
}

async fn read_chunked_body(reader: &mut BufReader<TcpStream>) -> std::io::Result<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let mut size_line = String::new();
        if reader.read_line(&mut size_line).await? == 0 {
            break;
        }
        let hex = size_line.trim().split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(hex, 16) else {
            break;
        };
        if size == 0 {
            let mut trailer = String::new();
            let _ = reader.read_line(&mut trailer).await?;
            break;
        }
        let mut chunk = vec![0u8; size];
        reader.read_exact(&mut chunk).await?;
        body.extend_from_slice(&chunk);
        let mut crlf = [0u8; 2];
        let _ = reader.read_exact(&mut crlf).await?;
    }
    Ok(body)
}

fn extract_user_text(body: &str) -> String {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(body) else {
        return String::new();
    };
    let content = json
        .get("messages")
        .and_then(|m| m.as_array())
        .and_then(|arr| {
            arr.iter()
                .rev()
                .find(|msg| msg.get("role").and_then(|r| r.as_str()) == Some("user"))
                .or_else(|| arr.last())
        })
        .and_then(|msg| msg.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("");

    const OPEN: &str = "<text>\n";
    const CLOSE: &str = "\n</text>";
    if let Some(start) = content.find(OPEN) {
        let after = &content[start + OPEN.len()..];
        if let Some(end) = after.rfind(CLOSE) {
            return after[..end].to_string();
        }
    }
    content.to_string()
}

fn status_reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        307 => "Temporary Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        418 => "I'm a teapot",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

fn main() {
    let mut port: u16 = 0;
    let mut delay_ms: u64 = 0;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                if let Some(val) = args.next() {
                    port = val.parse().expect("invalid --port value");
                }
            }
            "--delay-ms" => {
                if let Some(val) = args.next() {
                    delay_ms = val.parse().expect("invalid --delay-ms value");
                }
            }
            _ => {}
        }
    }

    let stub = start(port, Duration::from_millis(delay_ms));
    println!("listening http://127.0.0.1:{}", stub.port);
    let _ = std::io::stdout().flush();
    std::thread::park();
}
