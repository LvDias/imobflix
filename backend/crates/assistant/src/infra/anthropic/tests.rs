use std::io;
use std::sync::{Arc, LazyLock, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use time::macros::date;
use tracing::Dispatch;
use tracing::instrument::WithSubscriber;
use tracing::subscriber::NoSubscriber;

use super::*;
use crate::application::ports::{ReplyEnd, Told, ToolResult, ToolUse};

const KEY: &str = "invented-key";
const SECRET: &str = "Pergunta que não pode sair no log";

static SECOND_DISPATCH: LazyLock<Dispatch> = LazyLock::new(|| Dispatch::new(NoSubscriber::new()));

type Received = Arc<Mutex<Vec<(HeaderMap, Value)>>>;

async fn answer(
    State((received, status, body, delay)): State<(Received, u16, String, Duration)>,
    headers: HeaderMap,
    sent: Bytes,
) -> (StatusCode, [(&'static str, &'static str); 1], String) {
    let sent = serde_json::from_slice(&sent).unwrap();
    received.lock().unwrap().push((headers, sent));
    tokio::time::sleep(delay).await;
    let status = StatusCode::from_u16(status).unwrap();
    (status, [("request-id", "req_invented")], body)
}

/// A server of this test, never the real one.
async fn server(status: u16, body: String, delay: Duration) -> (Anthropic, Received) {
    let received = Received::default();
    let state = (received.clone(), status, body, delay);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Router::new().fallback(answer).with_state(state);
    tokio::spawn(async move { axum::serve(listener, router).await });
    let tools = vec![json!({ "name": "read_contact" })];
    let anthropic = Anthropic::with_silence(KEY, tools, Duration::from_millis(300)).unwrap();
    let endpoint = format!("http://{address}/v1/messages");
    (
        Anthropic {
            endpoint,
            ..anthropic
        },
        received,
    )
}

fn stream(events: &[Value]) -> String {
    let event = |event: &Value| format!("event: {}\ndata: {event}\n\n", event["type"]);
    events.iter().map(event).collect()
}

fn block(index: usize, start: Value, deltas: &[Value]) -> Vec<Value> {
    let mut events =
        vec![json!({ "type": "content_block_start", "index": index, "content_block": start })];
    events.extend(
        deltas
            .iter()
            .map(|delta| json!({ "type": "content_block_delta", "index": index, "delta": delta })),
    );
    events.push(json!({ "type": "content_block_stop", "index": index }));
    events
}

fn text(index: usize, pieces: &[&str]) -> Vec<Value> {
    let deltas: Vec<_> = pieces
        .iter()
        .map(|piece| json!({ "type": "text_delta", "text": piece }))
        .collect();
    block(index, json!({ "type": "text", "text": "" }), &deltas)
}

fn whole(blocks: Vec<Value>, stop_reason: &str) -> String {
    let mut events = vec![json!({ "type": "message_start", "message": { "content": [] } })];
    events.extend(blocks);
    events.push(json!({ "type": "message_delta", "delta": { "stop_reason": stop_reason } }));
    events.push(json!({ "type": "message_stop" }));
    stream(&events)
}

fn with_a_tool() -> String {
    let thinking = json!({ "type": "thinking", "thinking": "", "signature": "" });
    let signed = [
        json!({ "type": "thinking_delta", "thinking": "" }),
        json!({ "type": "signature_delta", "signature": "invented" }),
    ];
    let input = ["", "{\"text\":", " \"João\"}"]
        .map(|piece| json!({ "type": "input_json_delta", "partial_json": piece }));
    let tool = json!({ "type": "tool_use", "id": "use_1", "name": "read_contact", "input": {} });
    let bare = json!({ "type": "tool_use", "id": "use_2", "name": "list_books", "input": {} });
    let blocks = [
        block(0, thinking, &signed),
        text(1, &[""]),
        vec![json!({ "type": "ping" }), json!({ "type": "a_new_event" })],
        block(2, tool, &input),
        block(3, bare, &[]),
    ];
    whole(blocks.concat(), "tool_use")
}

fn read(body: &str, piece: usize) -> Result<ModelReply, String> {
    let mut reading = Reading::default();
    for bytes in body.as_bytes().chunks(piece) {
        reading.feed(bytes, &mut |_| {})?;
    }
    reading.finish()
}

#[test]
fn a_stream_is_read_whatever_the_size_of_its_pieces() {
    let body = with_a_tool();
    for piece in [1, 2, 7, body.len()] {
        let reply = read(&body, piece).unwrap();
        assert_eq!(reply.end, ReplyEnd::Tools);
        let uses = [
            ("use_1", "read_contact", json!({ "text": "João" })),
            ("use_2", "list_books", json!({})),
        ]
        .map(|(id, name, input)| ToolUse {
            id: id.into(),
            name: name.into(),
            input,
        });
        assert_eq!(reply.tool_uses, uses);
        let signed = json!({ "type": "thinking", "thinking": "", "signature": "invented" });
        assert_eq!((reply.blocks.len(), &reply.blocks[0]), (3, &signed));
        assert_eq!(reply.blocks[1]["input"], json!({ "text": "João" }));

        let said = whole(text(0, &["São ", "três."]), "end_turn").replace('\n', "\r\n");
        let reply = read(&said, piece).unwrap();
        assert_eq!(
            (reply.text.as_str(), reply.end),
            ("São três.", ReplyEnd::Complete)
        );
    }
}

#[test]
fn each_piece_of_the_text_is_told_as_it_arrives() {
    let mut told = Vec::new();
    let mut reading = Reading::default();
    let said = whole(text(0, &["São ", "três."]), "end_turn");
    let mut on_text = |piece: Told<'_>| match piece {
        Told::Text(piece) => told.push(piece.to_string()),
        Told::Usage(usage) => panic!("{usage:?}"),
    };
    reading.feed(said.as_bytes(), &mut on_text).unwrap();
    let mut on_text = |piece: Told<'_>| assert_eq!(piece, Told::Text(""));
    let tool = with_a_tool();
    Reading::default()
        .feed(tool.as_bytes(), &mut on_text)
        .unwrap();
    assert_eq!(told, ["São ", "três."]);
}

fn usage_told(events: &[Value]) -> Vec<Usage> {
    let mut told = Vec::new();
    let mut on_told = |piece: Told<'_>| {
        if let Told::Usage(usage) = piece {
            told.push(usage);
        }
    };
    let body = stream(events);
    Reading::default()
        .feed(body.as_bytes(), &mut on_told)
        .unwrap();
    told
}

#[test]
fn the_usage_is_told_at_the_start_and_with_the_output_only_at_the_end() {
    let start = json!({ "type": "message_start", "message": { "usage": {
        "input_tokens": 10, "cache_creation_input_tokens": 20,
        "cache_read_input_tokens": 30, "output_tokens": 1,
    } } });
    let delta = |usage| json!({ "type": "message_delta", "delta": {}, "usage": usage });
    let stop = json!({ "type": "message_stop" });
    let first = Usage {
        input: 10,
        cache_write: 20,
        cache_read: 30,
        output: None,
    };
    let so_far = delta(json!({ "output_tokens": 5 }));
    let halfway = [start.clone(), so_far.clone()];
    assert_eq!(usage_told(&halfway), [first]);
    let last = delta(json!({ "output_tokens": 9, "input_tokens": 12 }));
    let whole = Usage {
        input: 12,
        output: Some(9),
        ..first
    };
    let events = [start, so_far, last.clone(), stop.clone()];
    assert_eq!(usage_told(&events), [first, whole]);
    let unknown = json!({ "type": "message_start", "message": {} });
    assert!(usage_told(&[unknown, last, stop]).is_empty());
}

#[test]
fn a_reserve_is_never_less_than_the_price() {
    let anthropic = Anthropic::new(KEY, vec![json!({ "name": "read_contact" })]).unwrap();
    let usage = |input, cache_write, cache_read, output| Usage {
        input,
        cache_write,
        cache_read,
        output,
    };
    for (usage, price) in [
        (usage(1, 0, 0, Some(0)), 4),
        (usage(0, 1, 0, Some(0)), 5),
        (usage(0, 0, 1, Some(0)), 1),
        (usage(0, 0, 10, Some(0)), 2),
        (usage(0, 0, 0, Some(1)), 20),
        (usage(0, 0, 0, None), 80_000),
    ] {
        assert_eq!(anthropic.price(usage), price, "{usage:?}");
    }

    let question = Turn::Person("São três?".into());
    let most = |turns: &[Turn]| anthropic.most(turns, true).unwrap();
    let bytes = anthropic
        .body(std::slice::from_ref(&question), true)
        .to_string()
        .len() as i64;
    let dearest = usage(0, bytes, 0, None);
    assert!(most(std::slice::from_ref(&question)) > anthropic.price(dearest));

    let reply = |kind: &str, output_tokens| Turn::Reply {
        blocks: vec![json!({ "type": kind })],
        output_tokens,
    };
    let known = most(&[question.clone(), reply("thinking", Some(100))]);
    let unknown = most(&[question.clone(), reply("thinking", None)]);
    assert_eq!(unknown - known, 3_900 * 5);
    for kind in ["image", "document", "a_new_block"] {
        assert!(anthropic.most(&[reply(kind, None)], true).is_err());
    }
}

#[test]
fn only_a_finished_call_of_a_tool_is_run() {
    let half = [json!({ "type": "input_json_delta", "partial_json": "{\"text\": \"Jo" })];
    let tool = json!({ "type": "tool_use", "id": "use_1", "name": "read_contact", "input": {} });
    let cut = |stop_reason| read(&whole(block(0, tool.clone(), &half), stop_reason), 9);
    for (stop_reason, end) in [
        ("max_tokens", ReplyEnd::Cut),
        ("refusal", ReplyEnd::Refused),
        ("schema_enforcement_failed", ReplyEnd::Cut),
        ("model_context_window_exceeded", ReplyEnd::Cut),
        ("pause_turn", ReplyEnd::Cut),
        ("a_new_reason", ReplyEnd::Cut),
    ] {
        let reply = cut(stop_reason).unwrap();
        assert_eq!((reply.end, reply.tool_uses), (end, vec![]), "{stop_reason}");
    }
    assert!(cut("tool_use").is_err());
}

#[test]
fn a_stream_that_breaks_is_never_an_answer() {
    let said = whole(text(0, &["Pela metade"]), "end_turn");
    let halfway = said.split("event: \"message_stop\"").next().unwrap();
    assert!(halfway.len() < said.len());
    assert!(read(halfway, 5).is_err());
    let error =
        json!({ "type": "error", "error": { "type": "overloaded_error", "message": SECRET } });
    let broken = format!("{halfway}{}", stream(&[error]));
    assert_eq!(read(&broken, 5).unwrap_err(), "stream, overloaded_error");
    assert!(read("data: {\n", 5).is_err());
}

#[tokio::test]
async fn it_sends_the_documented_request() {
    let (anthropic, received) = server(200, with_a_tool(), Duration::ZERO).await;
    let first = [
        Turn::Person("Sem resposta".into()),
        Turn::Today(date!(2026 - 12 - 23)),
        Turn::Person("Quem é João?".into()),
    ];
    let reply = anthropic.reply(&first, true, &mut |_| {}).await.unwrap();
    let result = |id: &str, is_error| ToolResult {
        tool_use_id: id.into(),
        content: "{}".into(),
        is_error,
    };
    let mut second = first.to_vec();
    second.push(Turn::Reply {
        blocks: reply.blocks.clone(),
        output_tokens: None,
    });
    second.push(Turn::Results(vec![
        result("use_1", false),
        result("use_2", true),
    ]));
    anthropic.reply(&second, false, &mut |_| {}).await.unwrap();

    let received = received.lock().unwrap();
    let (headers, sent) = &received[0];
    assert_eq!(headers["x-api-key"], KEY);
    assert_eq!(headers["anthropic-version"], "2026-10-21");
    assert_eq!(
        (&sent["model"], &sent["stream"]),
        (&json!(MODEL), &json!(true))
    );
    let said = |text: &str| json!({ "type": "text", "text": text });
    let question = json!({ "role": "user", "content": [
        said("Sem resposta"),
        said("Hoje é quarta-feira, 2026-12-23."),
        said("Quem é João?"),
    ] });
    assert_eq!(sent["messages"], json!([question]));

    // Any of these changes the price that the reserve counts on.
    for dearer in ["ttl", "speed", "inference_geo", "service_tier"] {
        assert!(!sent.to_string().contains(&format!("\"{dearer}\"")));
    }

    let again = &received[1].1;
    for fixed in ["system", "tools", "model"] {
        assert_eq!(again[fixed], sent[fixed], "{fixed}");
    }
    assert_eq!(sent["tool_choice"], json!({ "type": "auto" }));
    assert_eq!(again["tool_choice"], json!({ "type": "none" }));
    let result = |id: &str, is_error: bool| json!({ "type": "tool_result", "tool_use_id": id, "content": "{}", "is_error": is_error });
    let expected = json!([
        question,
        { "role": "assistant", "content": reply.blocks },
        { "role": "user", "content": [result("use_1", false), result("use_2", true)] },
    ]);
    assert_eq!(again["messages"], expected);
}

#[test]
fn improving_a_text_goes_with_its_own_instructions_and_without_tools() {
    let turns = [Turn::Person("Texto inventado".into())];
    let anthropic = Anthropic::for_texts(KEY).unwrap();
    let sent = anthropic.body(&turns, false);
    assert_eq!(sent["system"][0]["text"], TEXT_INSTRUCTIONS);
    assert_eq!(sent["output_config"], json!({ "effort": "low" }));
    // The API refuses a choice of tool without tools and, for this model, all the others.
    for refused in [
        "tools",
        "tool_choice",
        "thinking",
        "temperature",
        "top_p",
        "top_k",
    ] {
        assert!(sent.get(refused).is_none(), "{refused}");
    }
    let bytes = sent.to_string().len() as i64;
    let dearest = Usage {
        cache_write: bytes,
        ..Default::default()
    };
    assert!(anthropic.most(&turns, false).unwrap() > anthropic.price(dearest));

    let chat = Anthropic::new(KEY, vec![json!({ "name": "read_contact" })]).unwrap();
    let sent = chat.body(&turns, true);
    assert_eq!(sent["system"][0]["text"], INSTRUCTIONS);
    assert_eq!(sent["output_config"], json!({ "effort": "medium" }));
}

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl io::Write for Logs {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_failure_is_sent_once_and_tells_neither_the_key_nor_a_text() {
    LazyLock::force(&SECOND_DISPATCH);
    let error =
        json!({ "type": "error", "error": { "type": "invalid_request_error", "message": SECRET } });
    let late = Duration::from_secs(2);
    let said = whole(text(0, &[SECRET]), "end_turn");
    let endless = whole(text(0, &[SECRET; 20_000]), "end_turn");
    let padded = format!("{}{error}", " ".repeat(REPLY_MAX_BYTES));
    let mut cases = vec![
        (
            200,
            stream(std::slice::from_ref(&error)),
            Duration::ZERO,
            "invalid_request_error",
        ),
        (200, said, late, "timeout"),
        (302, String::new(), Duration::ZERO, "status 302"),
        (200, endless, Duration::ZERO, "too big"),
        (500, padded, Duration::ZERO, "unknown error"),
    ];
    for (status, message, code) in [
        (
            400,
            "You have reached your specified API usage limits",
            None,
        ),
        (
            400,
            "You have reached your specified workspace API usage limits",
            None,
        ),
        (429, "", Some("enforced_spend_limit_reached")),
    ] {
        let message = format!("{message}. {SECRET}");
        let error = json!({ "type": "error", "error": {
            "type": "invalid_request_error", "message": message, "details": { "error_code": code },
        } });
        let reason = "spend limit reached at Anthropic";
        cases.push((status, error.to_string(), Duration::ZERO, reason));
    }
    for status in [400, 401, 408, 413, 429, 500, 529] {
        cases.push((
            status,
            error.to_string(),
            Duration::ZERO,
            "invalid_request_error",
        ));
    }
    for (status, body, delay, reason) in cases {
        let (anthropic, received) = server(status, body, delay).await;
        assert!(!format!("{anthropic:?}").contains(KEY));
        let logs = Logs::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        let question = [Turn::Person(SECRET.into())];
        let mut on_text = |_: Told<'_>| {};
        let asked = anthropic.reply(&question, true, &mut on_text);
        let error = asked.with_subscriber(subscriber).await.unwrap_err();
        let is_free = (400..500).contains(&status) && status != 408;
        assert_eq!(error.is_free, is_free, "{status}");
        let told = &error.reason;
        assert!(told.contains(reason), "{status} {told}");
        assert_eq!(received.lock().unwrap().len(), 1, "{status}");
        let logs = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
        let is_spend_limit = reason.starts_with("spend limit");
        assert_eq!(logs.contains("spend limit"), is_spend_limit, "{logs}");
        let shown = UseCaseError::ExternalService(told.clone()).body();
        let shown = serde_json::to_string(&shown).unwrap();
        for hidden in [KEY, SECRET] {
            for place in [told, &logs, &shown] {
                assert!(!place.contains(hidden), "{status} {place}");
            }
        }
    }
}

#[tokio::test]
async fn a_request_that_never_left_is_free_and_one_that_may_have_arrived_is_not() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let anthropic = Anthropic {
        endpoint: format!("http://{address}/v1/messages"),
        ..Anthropic::new(KEY, vec![]).unwrap()
    };
    let question = [Turn::Person("Quem é?".into())];
    let mut on_told = |_: Told<'_>| {};
    let hang_up = async {
        let (connection, _) = listener.accept().await.unwrap();
        connection.readable().await.unwrap();
    };
    let asked = anthropic.reply(&question, true, &mut on_told);
    let (asked, ()) = tokio::join!(asked, hang_up);
    assert!(!asked.unwrap_err().is_free);

    drop(listener);
    let asked = anthropic.reply(&question, true, &mut on_told).await;
    assert!(asked.unwrap_err().is_free);
}

#[test]
fn the_real_endpoint_is_anthropic() {
    let anthropic = Anthropic::new(KEY, vec![]).unwrap();
    assert_eq!(anthropic.endpoint, "https://api.anthropic.com/v1/messages");
    assert!(Anthropic::new("invented\n", vec![]).is_err());
}
