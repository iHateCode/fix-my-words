//! OpenRouter streaming HTTP client implementing the `Ai` trait.

use std::time::Duration;

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use tokio::time::Instant;
use unicode_segmentation::UnicodeSegmentation;

use crate::core::endpoint::Server;
use crate::core::{catalogue, prompt, resources};
use crate::types::{Ai, AiError, ApiKey, Ask};

/// The only address a real key is ever sent to.
pub const OPENROUTER_BASE: &str = "https://openrouter.ai/api/v1";
const HTTP_REFERER_VALUE: &str = "https://github.com/iHateCode/fix-my-words";
const X_TITLE_VALUE: &str = "Fix My Words";
const TOTAL_TIMEOUT: Duration = Duration::from_secs(60);
const IDLE_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_ERROR_BODY: usize = 8_192;
const MAX_REASON_CHARS: usize = 200;
/// Longest line that is kept while waiting for its end.
const MAX_LINE: usize = 1024 * 1024;
/// The model list is about half a megabyte today.
const MAX_MODEL_LIST: usize = 16 * 1024 * 1024;

pub struct OpenRouter {
    client: reqwest::Client,
    base: reqwest::Url,
    endpoint: reqwest::Url,
}

impl OpenRouter {
    pub fn new(server: &Server) -> OpenRouter {
        let mut builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(IDLE_TIMEOUT);

        let base = match server {
            Server::OpenRouter => {
                reqwest::Url::parse(OPENROUTER_BASE).expect("OpenRouter base URL is valid")
            }
            Server::Test(url) => {
                builder = builder.no_proxy();
                url.clone()
            }
        };

        let client = builder.build().expect("HTTP client configuration is valid");
        let endpoint = url(&base, &["chat", "completions"]);
        OpenRouter {
            client,
            base,
            endpoint,
        }
    }

    /// Asks OpenRouter about a key. `GET /key` answers 200 for one that works.
    pub async fn check_key(&self, key: &ApiKey) -> Result<(), AiError> {
        let request = self
            .client
            .get(url(&self.base, &["key"]))
            .header(AUTHORIZATION, bearer(key)?);
        get(request, Instant::now() + TOTAL_TIMEOUT).await?;
        Ok(())
    }

    /// The model list. It is public, so no key goes with the request.
    pub async fn models(&self) -> Result<Vec<catalogue::Model>, AiError> {
        let deadline = Instant::now() + TOTAL_TIMEOUT;
        let request = self.client.get(url(&self.base, &["models"]));
        let mut response = get(request, deadline).await?;
        let mut data = Vec::new();
        while let Some(chunk) = with_timeout(deadline, TOTAL_TIMEOUT, response.chunk())
            .await?
            .map_err(map_reqwest_error)?
        {
            if data.len() + chunk.len() > MAX_MODEL_LIST {
                return Err(AiError::BadResponse);
            }
            data.extend_from_slice(&chunk);
        }
        let text = std::str::from_utf8(&data).map_err(|_| AiError::BadResponse)?;
        catalogue::parse_models(text).map_err(|_| AiError::BadResponse)
    }
}

impl Ai for OpenRouter {
    async fn fix(&self, ask: Ask<'_>, on_piece: &mut dyn FnMut(&str)) -> Result<(), AiError> {
        let Some(key) = ask.key else {
            return Err(AiError::NoKey);
        };
        if key.expose().is_empty() {
            return Err(AiError::NoKey);
        }

        let auth = bearer(key)?;
        let body = serde_json::to_vec(&ChatRequest {
            model: &ask.model.id,
            messages: [
                ChatMessage {
                    role: "system",
                    content: resources::system_prompt(),
                },
                ChatMessage {
                    role: "user",
                    content: prompt::user_message(ask.text, ask.instruction),
                },
            ],
            stream: true,
            reasoning: ask
                .model
                .effort
                .as_deref()
                .map(|effort| Reasoning { effort }),
        })
        .map_err(|_| AiError::BadResponse)?;

        let deadline = Instant::now() + TOTAL_TIMEOUT;
        let request = self
            .client
            .post(self.endpoint.clone())
            .header(AUTHORIZATION, auth)
            .header(CONTENT_TYPE, "application/json")
            .header(HeaderName::from_static("http-referer"), HTTP_REFERER_VALUE)
            .header(HeaderName::from_static("x-title"), X_TITLE_VALUE)
            .body(body);

        let mut response = with_timeout(deadline, IDLE_TIMEOUT, request.send())
            .await?
            .map_err(map_reqwest_error)?;

        let status = response.status().as_u16();
        if status != 200 {
            let message = error_message(&mut response, deadline).await?;
            return Err(map_error(status, message.as_deref()));
        }

        let mut decoder = SseDecoder::default();
        loop {
            let chunk = with_timeout(deadline, IDLE_TIMEOUT, response.chunk())
                .await?
                .map_err(map_reqwest_error)?;
            let Some(bytes) = chunk else {
                break;
            };
            if decoder.push(&bytes, on_piece)? == StreamStep::Done {
                return decoder.finish();
            }
        }
        decoder.flush_tail(on_piece)?;
        decoder.finish()
    }
}

/// OpenRouter's own words from an error answer, if it has any. An answer that stalls is a time-out.
async fn error_message(
    response: &mut reqwest::Response,
    deadline: Instant,
) -> Result<Option<String>, AiError> {
    let mut data = Vec::new();
    while data.len() < MAX_ERROR_BODY {
        let remaining = MAX_ERROR_BODY - data.len();
        match with_timeout(deadline, IDLE_TIMEOUT, response.chunk()).await? {
            Ok(Some(chunk)) => data.extend_from_slice(&chunk[..chunk.len().min(remaining)]),
            Ok(None) | Err(_) => break,
        }
    }
    Ok(serde_json::from_slice::<ErrorBody>(&data)
        .ok()
        .and_then(|parsed| parsed.error.message))
}

fn bearer(key: &ApiKey) -> Result<HeaderValue, AiError> {
    let mut auth = HeaderValue::from_str(&format!("Bearer {}", key.expose()))
        .map_err(|_| AiError::Unauthorized)?;
    auth.set_sensitive(true);
    Ok(auth)
}

/// Sends a request that needs no reading of an error's words: any status but 200 is an error.
async fn get(
    request: reqwest::RequestBuilder,
    deadline: Instant,
) -> Result<reqwest::Response, AiError> {
    let response = with_timeout(deadline, TOTAL_TIMEOUT, request.send())
        .await?
        .map_err(map_reqwest_error)?;
    match response.status().as_u16() {
        200 => Ok(response),
        401 => Err(AiError::Unauthorized),
        402 => Err(AiError::OutOfCredit),
        429 => Err(AiError::RateLimited),
        other => Err(AiError::Server(other)),
    }
}

fn url(base: &reqwest::Url, path: &[&str]) -> reqwest::Url {
    let mut url = base.clone();
    url.path_segments_mut()
        .expect("HTTP(S) URL always supports path segments")
        .pop_if_empty()
        .extend(path);
    url
}

async fn with_timeout<F, T>(deadline: Instant, idle: Duration, future: F) -> Result<T, AiError>
where
    F: std::future::Future<Output = T>,
{
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(AiError::TimedOut);
    }
    tokio::time::timeout(remaining.min(idle), future)
        .await
        .map_err(|_| AiError::TimedOut)
}

fn map_reqwest_error(error: reqwest::Error) -> AiError {
    if error.is_timeout() {
        AiError::TimedOut
    } else {
        AiError::Network
    }
}

fn map_error(code: u16, message: Option<&str>) -> AiError {
    let reason: String = message
        .unwrap_or("")
        .graphemes(true)
        .take(MAX_REASON_CHARS)
        .collect();
    match code {
        400 | 404 => AiError::BadRequest(reason),
        401 => AiError::Unauthorized,
        402 => AiError::OutOfCredit,
        403 => AiError::Blocked(reason),
        408 => AiError::TimedOut,
        429 => AiError::RateLimited,
        other => AiError::Server(other),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StreamStep {
    Continue,
    Done,
}

#[derive(Default)]
struct SseDecoder {
    pending: Vec<u8>,
    got_text: bool,
    finish_reason: Option<String>,
}

impl SseDecoder {
    fn push(
        &mut self,
        chunk: &[u8],
        on_piece: &mut dyn FnMut(&str),
    ) -> Result<StreamStep, AiError> {
        // What is left from earlier pieces has no line break, so only the new bytes are searched.
        let mut search_from = self.pending.len();
        self.pending.extend_from_slice(chunk);
        let mut start = 0;
        while let Some(offset) = self.pending[search_from..].iter().position(|&b| b == b'\n') {
            let line_end = search_from + offset;
            let mut raw = &self.pending[start..line_end];
            if let Some(stripped) = raw.strip_suffix(b"\r") {
                raw = stripped;
            }
            let step = handle_line(&mut self.got_text, &mut self.finish_reason, raw, on_piece)?;
            start = line_end + 1;
            search_from = start;
            if step == StreamStep::Done {
                self.pending.clear();
                return Ok(StreamStep::Done);
            }
        }
        if start > 0 {
            self.pending.drain(..start);
        }
        if self.pending.len() > MAX_LINE {
            return Err(AiError::BadResponse);
        }
        Ok(StreamStep::Continue)
    }

    fn flush_tail(&mut self, on_piece: &mut dyn FnMut(&str)) -> Result<(), AiError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let mut tail = std::mem::take(&mut self.pending);
        if tail.last() == Some(&b'\r') {
            tail.pop();
        }
        let _ = handle_line(&mut self.got_text, &mut self.finish_reason, &tail, on_piece)?;
        Ok(())
    }

    fn finish(self) -> Result<(), AiError> {
        if !self.got_text {
            return Err(AiError::EmptyAnswer);
        }
        if self.finish_reason.as_deref() != Some("stop") {
            return Err(AiError::Incomplete);
        }
        Ok(())
    }
}

fn handle_line(
    got_text: &mut bool,
    finish_reason: &mut Option<String>,
    raw: &[u8],
    on_piece: &mut dyn FnMut(&str),
) -> Result<StreamStep, AiError> {
    // Other lines, such as keep-alive comments, are skipped before decoding: a bad byte there does no harm.
    let Some(payload) = raw.strip_prefix(b"data: ") else {
        return Ok(StreamStep::Continue);
    };
    let payload = std::str::from_utf8(payload).map_err(|_| AiError::BadResponse)?;
    if payload == "[DONE]" {
        return Ok(StreamStep::Done);
    }
    let chunk: StreamChunk = serde_json::from_str(payload).map_err(|_| AiError::BadResponse)?;
    if let Some(error) = chunk.error {
        let Some(code) = error.code else {
            return Err(AiError::BadResponse);
        };
        let code = u16::try_from(code).unwrap_or(500);
        return Err(map_error(code, error.message.as_deref()));
    }
    if let Some(choice) = chunk.choices.as_deref().and_then(|c| c.first()) {
        if let Some(piece) = choice.delta.as_ref().and_then(|d| d.content.as_deref())
            && !piece.is_empty()
        {
            *got_text = true;
            on_piece(piece);
        }
        if let Some(reason) = choice.finish_reason.as_deref() {
            *finish_reason = Some(reason.to_string());
        }
    }
    Ok(StreamStep::Continue)
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: [ChatMessage<'a>; 2],
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<Reasoning<'a>>,
}

#[derive(Serialize)]
struct Reasoning<'a> {
    effort: &'a str,
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: String,
}

#[derive(Deserialize)]
struct OpenRouterError {
    code: Option<i64>,
    message: Option<String>,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: OpenRouterError,
}

#[derive(Deserialize)]
struct StreamChunk {
    choices: Option<Vec<StreamChoice>>,
    error: Option<OpenRouterError>,
}

#[derive(Deserialize)]
struct StreamChoice {
    delta: Option<StreamDelta>,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct StreamDelta {
    content: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_handles_split_lines_and_split_utf8_bytes() {
        let full = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"caf\u{00E9} \u{2713}\"},\"finish_reason\":null}]}\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n",
        )
        .as_bytes();

        let mut decoder = SseDecoder::default();
        let mut pieces = Vec::new();
        // Feed one byte at a time so every multi-byte UTF-8 sequence and line is split across chunks.
        for byte in full {
            let step = decoder
                .push(std::slice::from_ref(byte), &mut |p| {
                    pieces.push(p.to_string())
                })
                .expect("valid SSE chunk");
            if step == StreamStep::Done {
                break;
            }
        }
        decoder.finish().expect("stream finished with stop");
        assert!(pieces == ["caf\u{00E9} \u{2713}"]);
    }

    /// Every piece in one push, then the end of the stream.
    fn decode(stream: &[u8]) -> (String, Result<(), AiError>) {
        let mut decoder = SseDecoder::default();
        let mut text = String::new();
        let end = decoder
            .push(stream, &mut |piece| text.push_str(piece))
            .and_then(|_| decoder.finish());
        (text, end)
    }

    const ANSWER: &[u8] =
        b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n";

    #[test]
    fn a_bad_byte_matters_only_in_a_data_line() {
        let (text, end) = decode(&[b": keep-alive \xff\n", ANSWER].concat());
        assert_eq!((text.as_str(), end), ("ok", Ok(())));

        let (text, end) = decode(&[b"data: \xff\n", ANSWER].concat());
        assert_eq!((text.as_str(), end), ("", Err(AiError::BadResponse)));
    }

    #[test]
    fn a_mid_stream_error_without_a_code_is_a_bad_response() {
        let (_, end) = decode(b"data: {\"error\":{\"message\":\"m\"}}\n");
        assert_eq!(end, Err(AiError::BadResponse));
        let (_, end) = decode(b"data: {\"error\":{\"code\":502,\"message\":\"m\"}}\n");
        assert_eq!(end, Err(AiError::Server(502)));
    }

    #[test]
    fn a_line_may_be_long_but_not_endless() {
        let mut decoder = SseDecoder::default();
        let mut push = |bytes: &[u8]| decoder.push(bytes, &mut |_| {}).map(|_| ());
        assert_eq!(push(&vec![b'x'; MAX_LINE]), Ok(()));
        assert_eq!(push(b"\n"), Ok(()));
        // The limit is for one line, not for the whole answer.
        assert_eq!(push(&vec![b'x'; MAX_LINE]), Ok(()));
        assert_eq!(push(b"x"), Err(AiError::BadResponse));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn an_error_answer_that_stalls_is_a_time_out() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let head = b"HTTP/1.1 503 Unavailable\r\nContent-Length: 100\r\n\r\n{\"error\":";
            stream.write_all(head).unwrap();
            stream // kept open, and silent
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut response = client.get(address).send().await.unwrap();
        assert_eq!(response.status(), 503);
        let _open = server.join().unwrap();

        tokio::time::pause(); // from here the clock jumps to the next limit
        let deadline = Instant::now() + TOTAL_TIMEOUT;
        let message = error_message(&mut response, deadline).await;
        assert_eq!(message, Err(AiError::TimedOut));
    }
}
