//! The request to OpenRouter and the reading of its answer, through real HTTP to the stand-in server.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use fix_my_words_poc::core::endpoint::Server;
use fix_my_words_poc::core::openrouter::OpenRouter;
use fix_my_words_poc::types::*;
use serde_json::Value;

#[allow(dead_code)]
#[path = "../examples/stub_openrouter.rs"]
mod stub;

fn shared(path: &str) -> String {
    let path = format!("{}/../shared/{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).expect(&path)
}

fn suite(name: &str, count: usize) -> Vec<Value> {
    let suite: Value = serde_json::from_str(&shared("tests/ai-streams.json")).unwrap();
    let cases = suite[name].as_array().expect(name).clone();
    assert_eq!(cases.len(), count, "{name}");
    cases
}

fn client(base: &str) -> OpenRouter {
    OpenRouter::new(&Server::Test(base.parse().expect("an address")))
}

fn model(id: &str, effort: Option<&str>) -> Model {
    Model {
        id: id.into(),
        effort: effort.map(Into::into),
    }
}

/// One request: the pieces that arrived, and how it ended.
async fn fix(
    base: &str,
    key: Option<&ApiKey>,
    text: &str,
    instruction: &str,
    model: &Model,
) -> (Vec<String>, Result<(), AiError>) {
    let mut pieces = vec![];
    let ask = Ask {
        key,
        text,
        instruction,
        model,
    };
    let client = client(base);
    let end = tokio::time::timeout(
        Duration::from_secs(10),
        client.fix(ask, &mut |piece| pieces.push(piece.to_string())),
    )
    .await
    .expect("no end within 10 s");
    (pieces, end)
}

async fn plain_fix(base: &str) -> (Vec<String>, Result<(), AiError>) {
    let key = ApiKey::new("sk-or-test");
    fix(
        base,
        key.as_ref(),
        "teh cat",
        "Fix",
        &model("a/model", None),
    )
    .await
}

fn error(expected: &Value) -> AiError {
    let reason = || expected["reason"].as_str().unwrap().to_string();
    match expected["kind"].as_str().unwrap() {
        "noKey" => AiError::NoKey,
        "unauthorized" => AiError::Unauthorized,
        "outOfCredit" => AiError::OutOfCredit,
        "badRequest" => AiError::BadRequest(reason()),
        "blocked" => AiError::Blocked(reason()),
        "rateLimited" => AiError::RateLimited,
        "server" => AiError::Server(expected["code"].as_u64().unwrap() as u16),
        "timedOut" => AiError::TimedOut,
        "network" => AiError::Network,
        "emptyAnswer" => AiError::EmptyAnswer,
        "incomplete" => AiError::Incomplete,
        "badResponse" => AiError::BadResponse,
        other => panic!("unknown error {other}"),
    }
}

fn texts(value: &Value) -> Vec<&str> {
    let list = value.as_array().expect("a list");
    list.iter().map(|v| v.as_str().unwrap()).collect()
}

#[tokio::test(flavor = "current_thread")]
async fn the_shared_stream_cases() {
    let stub = stub::start(0, Duration::ZERO);
    for case in suite("stream_cases", 30) {
        let id = case["id"].as_str().unwrap();
        let expected = &case["expected"];
        let (pieces, end) = plain_fix(&stub.base(id)).await;
        match expected.get("error") {
            None => {
                assert_eq!(end, Ok(()), "{id}");
                assert_eq!(pieces, texts(&expected["pieces"]), "{id}");
                assert_eq!(
                    pieces.concat(),
                    expected["result"].as_str().unwrap(),
                    "{id}"
                );
            }
            Some(wanted) => {
                let wanted = error(wanted);
                // `Debug` hides OpenRouter's words, so compare the whole value too.
                assert!(end == Err(wanted), "{id}: {end:?}");
                if let Some(before) = expected.get("pieces_before_error") {
                    assert_eq!(pieces, texts(before), "{id}");
                }
            }
        }
    }
    assert_eq!(stub.requests().len(), 30);
}

#[tokio::test(flavor = "current_thread")]
async fn the_shared_request_cases() {
    let system = shared("system-prompt.txt").replace("\r\n", "\n");
    for case in suite("request_cases", 3) {
        let id = case["id"].as_str().unwrap();
        let (input, expected) = (&case["input"], &case["expected"]);
        let stub = stub::start(0, Duration::ZERO);
        let key = ApiKey::new(input["key"].as_str().unwrap());
        let chosen = model(
            input["model"]["id"].as_str().unwrap(),
            input["model"]["effort"].as_str(),
        );
        let (_, end) = fix(
            &stub.base("normal"),
            key.as_ref(),
            input["text"].as_str().unwrap(),
            input["instruction"].as_str().unwrap(),
            &chosen,
        )
        .await;
        assert_eq!(end, Ok(()), "{id}");
        let requests = stub.requests();
        assert_eq!(requests.len(), 1, "{id}");
        let request = &requests[0];
        let body: Value = serde_json::from_str(&request.body).expect("a JSON body");

        if let Some(method) = expected.get("method") {
            assert_eq!(request.method, method.as_str().unwrap(), "{id}");
        }
        if let Some(suffix) = expected.get("path_suffix") {
            assert_eq!(
                request.path,
                format!("/normal/api/v1{}", suffix.as_str().unwrap()),
                "{id}"
            );
        }
        if let Some(headers) = expected.get("headers") {
            for (name, value) in headers.as_object().unwrap() {
                let got: Vec<&str> = request
                    .headers
                    .iter()
                    .filter(|(n, _)| n.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.as_str())
                    .collect();
                assert_eq!(got, [value.as_str().unwrap()], "{id}: {name}");
            }
        }
        let wanted = &expected["body"];
        if let Some(content) = wanted.get("user_content") {
            assert_eq!(&body["messages"][1]["content"], content, "{id}");
            continue;
        }
        let mut wanted = wanted.clone();
        let absent = wanted
            .as_object_mut()
            .unwrap()
            .remove("reasoning_absent")
            .is_some();
        assert_eq!(absent, body.get("reasoning").is_none(), "{id}");
        assert_eq!(
            wanted["messages"][0]["content"],
            "@file:../system-prompt.txt"
        );
        wanted["messages"][0]["content"] = system.clone().into();
        assert_eq!(body, wanted, "{id}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn without_a_key_no_request_is_made() {
    let stub = stub::start(0, Duration::ZERO);
    for case in suite("no_key_cases", 2) {
        let key = case["input"]["key"].as_str().and_then(ApiKey::new);
        let (pieces, end) = fix(
            &stub.base("normal"),
            key.as_ref(),
            "a",
            "b",
            &model("a/model", None),
        )
        .await;
        assert_eq!(end, Err(error(&case["expected"]["error"])));
        assert!(pieces.is_empty());
    }
    assert!(stub.requests().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn a_redirect_is_not_followed() {
    let stub = stub::start(0, Duration::ZERO);
    let (pieces, end) = plain_fix(&stub.base("redirect")).await;
    assert_eq!(end, Err(AiError::Server(307)));
    assert!(pieces.is_empty());
    assert_eq!(stub.requests().len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn the_echo_route_fixes_teh() {
    let stub = stub::start(0, Duration::ZERO);
    let (pieces, end) = plain_fix(&stub.base("echo")).await;
    assert_eq!(end, Ok(()));
    assert_eq!(pieces.concat(), "the cat");
}

/// The clock is paused once the request has arrived, so it jumps ahead to the limit. Paused any
/// sooner, it could jump past the limit while still connecting.
#[tokio::test(flavor = "current_thread")]
async fn silence_ends_after_20_seconds() {
    let stub = stub::start(0, Duration::ZERO);
    let base = stub.base("silent");
    let key = ApiKey::new("sk-or-test");
    let model = model("a/model", None);
    let client = client(&base);
    let ask = Ask {
        key: key.as_ref(),
        text: "teh cat",
        instruction: "Fix",
        model: &model,
    };
    let mut ignore = |_: &str| {};
    let fix = client.fix(ask, &mut ignore);
    tokio::pin!(fix);
    let arrived = async {
        while stub.requests().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::select! {
        end = &mut fix => panic!("ended at once: {end:?}"),
        () = arrived => {}
    }
    tokio::time::pause();
    let begin = tokio::time::Instant::now();
    let end = tokio::time::timeout(Duration::from_secs(300), fix).await;
    assert_eq!(end, Ok(Err(AiError::TimedOut)));
    let waited = begin.elapsed().as_secs();
    assert!((19..=21).contains(&waited), "{waited} s");
}

/// A request that runs on after the person dismissed it can cost money, so the server here watches
/// for the connection to close.
#[tokio::test(flavor = "current_thread")]
async fn dropping_the_request_closes_the_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (got, arrived) = tokio::sync::oneshot::channel();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buffer = [0; 65536];
        assert!(stream.read(&mut buffer).unwrap() > 0);
        got.send(()).unwrap();
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => return true,
                Ok(_) => {}
                // A reset closes it too. Only running out of time means it stayed open.
                Err(error) => {
                    use std::io::ErrorKind::{TimedOut, WouldBlock};
                    return !matches!(error.kind(), TimedOut | WouldBlock);
                }
            }
        }
    });
    let base = format!("http://127.0.0.1:{port}/x/api/v1");
    tokio::select! {
        _ = plain_fix(&base) => panic!("no answer was sent"),
        got = arrived => got.unwrap(),
    }
    let closed = tokio::task::spawn_blocking(move || server.join().unwrap());
    assert!(closed.await.unwrap(), "the connection stayed open");
}

#[tokio::test(flavor = "current_thread")]
async fn nobody_listening_is_a_network_error() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (_, end) = plain_fix(&format!("http://127.0.0.1:{port}/x/api/v1")).await;
    assert_eq!(end, Err(AiError::Network));
}

/// A line, and a character inside it, split between two network chunks. The stand-in cannot split
/// where a test wants, so this test has its own one-answer server.
#[tokio::test(flavor = "current_thread")]
async fn a_line_split_between_chunks_is_joined() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        // Take the whole request first: closing with bytes unread resets the connection.
        let mut request = vec![];
        let mut buffer = [0; 4096];
        loop {
            let read = stream.read(&mut buffer).unwrap();
            assert!(read > 0, "the request ended early");
            request.extend_from_slice(&buffer[..read]);
            let text = String::from_utf8_lossy(&request);
            let Some((head, body)) = text.split_once("\r\n\r\n") else {
                continue;
            };
            let length = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .map(|(_, value)| value.trim().parse::<usize>().unwrap())
                .expect("a content length");
            if body.len() >= length {
                break;
            }
        }
        let answer = "data: {\"choices\":[{\"delta\":{\"content\":\"café\"},\"finish_reason\":null}]}\n\n\
                      data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        let inside = answer.find('é').unwrap() + 1;
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        for chunk in [&answer.as_bytes()[..inside], &answer.as_bytes()[inside..]] {
            stream.write_all(chunk).unwrap();
            stream.flush().unwrap();
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    let (pieces, end) = plain_fix(&format!("http://127.0.0.1:{port}/x/api/v1")).await;
    server.join().unwrap();
    assert_eq!(end, Ok(()));
    assert_eq!(pieces, ["café"]);
}
