use assistant::{
    Answer, AskRequest, AssistantContext, Model, ModelError, ModelReply, OnTold, ReplyEnd, Told,
    ToolUse, Turn, Usage, answer_lines,
};
use async_trait::async_trait;
use axum::response::Response;
use tokio::sync::{mpsc, watch};

use super::assistant_locks::{contexts, session_of};
use super::assistant_reading::{account, api, every_input};
use super::terms::{IN_FORCE, auth_asking_for, router_asking_for};
use super::*;
use crate::assistant_chat::{ApiTools, Chat, SignedInSession, definitions};
use crate::assistant_members::AuthAssistantMembers;
use crate::assistant_records::AccountRecords;

/// Asks for one tool and, when its result arrives, looks at what is already stored. When it hangs,
/// it says the answer and never ends.
struct OneTool {
    pool: PgPool,
    name: String,
    input: Value,
    hangs: bool,
    found: Mutex<Option<(bool, i64, i64)>>,
}

#[async_trait]
impl Model for OneTool {
    async fn reply(
        &self,
        turns: &[Turn],
        _: bool,
        on_told: &mut OnTold<'_>,
    ) -> Result<ModelReply, ModelError> {
        let reply = |text: &str, tool_uses, end| ModelReply {
            blocks: vec![],
            text: text.into(),
            tool_uses,
            end,
        };
        let Some(Turn::Results(results)) = turns.last() else {
            let tool_use = ToolUse {
                id: "use_1".into(),
                name: self.name.clone(),
                input: self.input.clone(),
            };
            return Ok(reply("", vec![tool_use], ReplyEnd::Tools));
        };
        let (audited, linked) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM kernel.outbox WHERE payload->>'action' = 'consulted' \
             AND payload->'changes'->>'tool' = $1), \
             (SELECT count(*) FROM assistant.conversation_records)",
        )
        .bind(&self.name)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        *self.found.lock().unwrap() = Some((results[0].is_error, audited, linked));
        let text = "Primeira linha.\nPronto";
        if self.hangs {
            on_told(Told::Usage(Usage {
                input: 7,
                ..Default::default()
            }));
        }
        on_told(Told::Text(text));
        if self.hangs {
            std::future::pending::<()>().await;
        }
        Ok(reply(text, vec![], ReplyEnd::Complete))
    }

    fn most(&self, _: &[Turn], _: bool) -> Result<i64, UseCaseError> {
        Ok(10)
    }

    fn price(&self, usage: Usage) -> i64 {
        usage.input
    }

    fn name(&self) -> &'static str {
        "invented-model"
    }
}

/// Says two lines and, when it hangs, never ends.
pub(super) struct TwoLines {
    hangs: bool,
    has_said: Mutex<bool>,
}

pub(super) fn two_lines(hangs: bool) -> Arc<TwoLines> {
    Arc::new(TwoLines {
        hangs,
        has_said: Mutex::default(),
    })
}

#[async_trait]
impl Model for TwoLines {
    async fn reply(
        &self,
        _: &[Turn],
        _: bool,
        on_told: &mut OnTold<'_>,
    ) -> Result<ModelReply, ModelError> {
        let text = "Primeira linha.\nLigue 62 98888-0002";
        on_told(Told::Usage(Usage {
            input: 7,
            ..Default::default()
        }));
        on_told(Told::Text(text));
        *self.has_said.lock().unwrap() = true;
        if self.hangs {
            std::future::pending::<()>().await;
        }
        Ok(ModelReply {
            blocks: vec![],
            text: text.into(),
            tool_uses: vec![],
            end: ReplyEnd::Complete,
        })
    }

    fn most(&self, _: &[Turn], _: bool) -> Result<i64, UseCaseError> {
        Ok(10)
    }

    fn price(&self, usage: Usage) -> i64 {
        usage.input
    }

    fn name(&self) -> &'static str {
        "invented-model"
    }
}

async fn turn_on(web: &Router, session: &str) {
    let on = json!({ "enabled": true, "text_version": 1 });
    let (status, _) = call(web, session, "PUT", "/api/assistant", on).await;
    assert_eq!(status, 200);
    let text = json!({ "text_version": 1 });
    let (status, _) = call(web, session, "POST", "/api/assistant/acceptances", text).await;
    assert_eq!(status, 204);
}

fn context_of(pool: &PgPool, auth: &AuthContext) -> AssistantContext {
    let members = Arc::new(AuthFinanceMembers(auth.clone()));
    AssistantContext {
        pool: pool.clone(),
        config: assistant_on().map(|chat| chat.config),
        members: Arc::new(AuthAssistantMembers(auth.clone())),
        records: Arc::new(AccountRecords {
            pool: pool.clone(),
            finance: FinanceContext::new(pool.clone(), members),
        }),
    }
}

#[sqlx::test(migrations = false)]
async fn an_answer_comes_by_lines_and_closing_it_keeps_what_was_shown(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    turn_on(&web, &session).await;
    let (auth, _) = contexts(&pool);
    let context = context_of(&pool, &auth);
    let user = session_of(&pool, ana.user_id).await;
    let ask = async |model: Arc<TwoLines>, question: &str| {
        let session = SignedInSession {
            auth: auth.clone(),
            user,
            workspace_id: ana.workspace_id,
        };
        let request = AskRequest {
            action_id: None,
            conversation_id: None,
            question: question.into(),
        };
        let tools = Arc::new(ApiTools { api: api(&pool) });
        answer_lines(
            Arc::new(context.ask(tools, model)),
            Box::new(session),
            request,
            watch::channel(false).1,
        )
        .await
    };
    let refused = ask(two_lines(false), " ").await;
    assert!(matches!(refused, Err(UseCaseError::Validation { .. })));

    let response = ask(two_lines(false), "Pergunta inventada").await.unwrap();
    assert_eq!(response.headers()["content-type"], "application/x-ndjson");
    let body = axum::body::to_bytes(response.into_body(), 100_000).await;
    let body = String::from_utf8(body.unwrap().to_vec()).unwrap();
    let events: Vec<Value> = body
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let kinds: Vec<_> = events.iter().map(|event| event["type"].clone()).collect();
    assert_eq!(kinds, ["started", "lines", "done"]);
    assert_eq!(events[1]["text"], "Primeira linha.\n");
    assert_eq!(events[2]["is_stored"], true);
    assert_eq!(events[2]["answer"]["has_outside_contact"], true);
    let stored = async |id: &Value| {
        let uri = format!("/api/assistant/conversations/{}", id.as_str().unwrap());
        get_as(&web, &session, &uri).await.1["data"]["messages"].clone()
    };
    let messages = stored(&events[0]["conversation_id"]).await;
    assert_eq!(messages[0]["text"], "Pergunta inventada");
    assert_eq!(messages[1]["text"], events[2]["answer"]["text"]);
    assert_eq!(messages[1]["has_outside_contact"], true);
    assert_eq!(messages[0]["answer_to"], Value::Null);
    for answer in [&messages[1], &events[2]["answer"]] {
        assert_eq!(answer["answer_to"], messages[0]["id"]);
    }

    let hanging = two_lines(true);
    let response = ask(hanging.clone(), "Pergunta parada").await.unwrap();
    while !*hanging.has_said.lock().unwrap() {
        tokio::task::yield_now().await;
    }
    drop(response);
    let mut kept = None;
    for _ in 0..100 {
        kept = sqlx::query_scalar::<_, String>(
            "SELECT body FROM assistant.messages WHERE is_interrupted",
        )
        .fetch_optional(&pool)
        .await
        .unwrap();
        if kept.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(kept.as_deref(), Some("Primeira linha.\n"));
    let charged: Vec<Option<i64>> =
        sqlx::query_scalar("SELECT charged_micros FROM assistant.model_calls")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(charged, [Some(7), Some(7)]);
    let paired: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM assistant.messages answer JOIN assistant.messages question \
         ON question.id = answer.answer_to AND question.author = 'person' \
         AND question.conversation_id = answer.conversation_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(paired, 2);
}

#[sqlx::test(migrations = false)]
async fn with_new_terms_pending_each_person_reads_and_erases_their_own_and_cannot_ask(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let before = router(pool.clone());
    let (_, [owner, broker, _]) = customer_ownership::agency(&pool).await;
    let session = owner.sign_in(&before).await;
    let other = broker.sign_in(&before).await;
    turn_on(&before, &session).await;
    let user = session_of(&pool, owner.user_id).await;
    let ask = async |auth: AuthContext, conversation_id: Option<Uuid>| {
        let model = two_lines(false);
        let context = context_of(&pool, &auth);
        let session = SignedInSession {
            auth,
            user,
            workspace_id: owner.workspace_id,
        };
        let request = AskRequest {
            action_id: None,
            conversation_id,
            question: "Pergunta inventada".into(),
        };
        let tools = Arc::new(ApiTools { api: api(&pool) });
        let answer = answer_lines(
            Arc::new(context.ask(tools, model.clone())),
            Box::new(session),
            request,
            watch::channel(false).1,
        )
        .await;
        let body = match answer {
            Ok(response) => axum::body::to_bytes(response.into_body(), 100_000).await,
            Err(error) => return Err((error, *model.has_said.lock().unwrap())),
        };
        let body = String::from_utf8(body.unwrap().to_vec()).unwrap();
        let started: Value = serde_json::from_str(body.lines().next().unwrap()).unwrap();
        Ok(started["conversation_id"]
            .as_str()
            .unwrap()
            .parse::<Uuid>()
            .unwrap())
    };
    let (auth, _) = contexts(&pool);
    let id: Uuid = ask(auth, None).await.unwrap();

    let web = router_asking_for(&pool, IN_FORCE);
    let shown = async |cookies: &str, method: &str, uri: &str| {
        let (_, me) = get_as(&web, cookies, "/api/me").await;
        let pending = &me["data"]["pending_terms"];
        let account = pending["active_workspace_id"].as_str().unwrap();
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("sec-fetch-site", "same-origin")
            .header(SHOWN_WORKSPACE, account)
            .header(header::COOKIE, cookies)
            .body(Body::empty())
            .unwrap();
        web.clone().oneshot(request).await.unwrap().status()
    };
    let list = "/api/assistant/conversations";
    let uri = format!("{list}/{id}");
    let (status, contacts) = get_as(&web, &session, "/api/contacts").await;
    assert_eq!(
        (status.as_u16(), &contacts["error"]["code"]),
        (403, &json!("terms_outdated"))
    );
    let (status, listed) = get_as(&web, &session, list).await;
    assert_eq!(status, 200);
    assert_eq!(listed["data"][0]["id"], json!(id));
    let (status, found) = get_as(&web, &session, &uri).await;
    assert_eq!(status, 200);
    assert_eq!(found["data"]["messages"].as_array().unwrap().len(), 2);

    for conversation_id in [None, Some(id)] {
        let auth = auth_asking_for(&pool, IN_FORCE);
        let (refused, has_said) = ask(auth, conversation_id).await.unwrap_err();
        assert!(matches!(refused, UseCaseError::TermsOutdated));
        assert!(!has_said);
    }
    let text = json!({ "text_version": 1 });
    let acceptances = "/api/assistant/acceptances";
    let (status, refused) = call(&web, &session, "POST", acceptances, text).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (403, &json!("terms_outdated"))
    );

    let (status, listed) = get_as(&web, &other, list).await;
    assert_eq!((status.as_u16(), &listed["data"]), (200, &json!([])));
    for method in ["GET", "DELETE"] {
        assert_eq!(shown(&other, method, &uri).await, 404, "{method}");
    }
    let messages = async || -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM assistant.messages")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    assert_eq!(messages().await, 2);
    assert_eq!(shown(&session, "DELETE", &uri).await, 204);
    assert_eq!(messages().await, 0);
}

#[sqlx::test(migrations = false)]
async fn each_tool_is_linked_and_audited_before_the_model_sees_its_result(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = account(&pool, &web, Person::ana(&pool).await, "Azul").await;
    let session = ana.person.sign_in(&web).await;
    turn_on(&web, &session).await;
    let (auth, _) = contexts(&pool);
    let context = context_of(&pool, &auth);
    let signed_in = async |workspace_id| SignedInSession {
        auth: auth.clone(),
        user: session_of(&pool, ana.person.user_id).await,
        workspace_id,
    };
    let tools = Arc::new(ApiTools { api: api(&pool) });
    let ask = async |name: &str, input: &Value, workspace_id| {
        let model = Arc::new(OneTool {
            pool: pool.clone(),
            name: name.into(),
            input: input.clone(),
            hangs: false,
            found: Mutex::default(),
        });
        let request = AskRequest {
            action_id: None,
            conversation_id: None,
            question: "Pergunta inventada".into(),
        };
        let ask = context.ask(tools.clone(), model.clone());
        let (events, _open) = mpsc::unbounded_channel();
        let asked = ask
            .handle(&signed_in(workspace_id).await, request, &events)
            .await;
        let found = *model.found.lock().unwrap();
        (asked.map(|asked| asked.answer), found)
    };

    let inputs = every_input(&ana);
    let names: Vec<_> = inputs.iter().map(|(name, _)| json!(name)).collect();
    let mut defined: Vec<_> = definitions()
        .into_iter()
        .map(|tool| tool["name"].clone())
        .collect();
    assert_eq!(defined.len(), names.len());
    defined.retain(|name| !names.contains(name));
    assert!(defined.is_empty(), "{defined:?}");

    let mut before = 0;
    for (name, input) in &inputs {
        let (answer, found) = ask(name, input, ana.person.workspace_id).await;
        let answer = answer.unwrap();
        assert!(
            matches!(
                answer,
                Answer::Written {
                    is_stored: true,
                    ..
                }
            ),
            "{name}"
        );
        let (is_error, audited, linked) = found.unwrap();
        assert_eq!((is_error, audited), (false, 1), "{name}");
        assert_eq!(linked > before, *name != "list_stages", "{name}");
        before = linked;
    }

    let missing = json!({ "id": Uuid::now_v7() });
    let (_, found) = ask("read_contact", &missing, ana.person.workspace_id).await;
    assert_eq!(found, Some((true, 2, before)));
    let (elsewhere, found) = ask("list_books", &json!({}), Uuid::now_v7()).await;
    assert!(matches!(elsewhere, Err(UseCaseError::WorkspaceChanged)));
    assert_eq!(found, None);
}

async fn send_by_the_route(web: &Router, session: &str, question: &Value) -> Response {
    let request = Request::builder()
        .method("POST")
        .uri("/api/assistant/messages")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .header(header::COOKIE, session)
        .body(Body::from(question.to_string()))
        .unwrap();
    web.clone().oneshot(request).await.unwrap()
}

/// The route as the page calls it: status, content type and one value for each line.
async fn ask_by_the_route(
    web: &Router,
    session: &str,
    question: &Value,
) -> (u16, String, Vec<Value>) {
    let response = send_by_the_route(web, session, question).await;
    let status = response.status().as_u16();
    let kind = response.headers()["content-type"].to_str().unwrap().into();
    let body = to_bytes(response.into_body(), 100_000).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    let lines = body.lines().map(|line| serde_json::from_str(line).unwrap());
    (status, kind, lines.collect())
}

#[sqlx::test(migrations = false)]
async fn the_page_asks_only_after_the_acceptance_and_only_in_its_own_open_conversation(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = Person::ana(&pool).await.sign_in(&web).await;
    let bia = Person::bia(&pool, "owner").await.sign_in(&web).await;
    let question = json!({ "question": "Pergunta inventada" });
    let messages = async || -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM assistant.messages")
            .fetch_one(&pool)
            .await
            .unwrap()
    };

    let on = json!({ "enabled": true, "text_version": 1 });
    let refused = async |expected: u16, session: &str, question: &Value| {
        let (status, _, answer) = ask_by_the_route(&web, session, question).await;
        assert_eq!(status, expected, "{answer:?}");
        answer[0]["error"]["code"].clone()
    };
    assert_eq!(refused(401, "", &question).await, "unauthorized");
    assert_eq!(refused(409, &ana, &question).await, "conflict");
    let (status, _) = call(&web, &ana, "PUT", "/api/assistant", on).await;
    assert_eq!(status, 200);
    assert_eq!(refused(409, &ana, &question).await, "conflict");
    turn_on(&web, &ana).await;
    turn_on(&web, &bia).await;
    for invalid in [json!({}), json!({ "question": " " })] {
        refused(422, &ana, &invalid).await;
    }
    assert_eq!(messages().await, 0);

    let (status, kind, lines) = ask_by_the_route(&web, &ana, &question).await;
    assert_eq!((status, kind.as_str()), (200, "application/x-ndjson"));
    let kinds: Vec<_> = lines.iter().map(|line| line["type"].clone()).collect();
    assert_eq!(kinds, ["started", "lines", "done"]);
    let id = lines[0]["conversation_id"].clone();
    let again = json!({ "conversation_id": id, "question": "Outra pergunta" });
    assert_eq!(ask_by_the_route(&web, &ana, &again).await.0, 200);
    assert_eq!(messages().await, 4);

    assert_eq!(refused(404, &bia, &again).await, "not_found");
    sqlx::query(
        "INSERT INTO assistant.conversation_records (workspace_id, conversation_id, kind, record_id, read_at) \
         SELECT workspace_id, id, 'contact', $1, now() FROM assistant.conversations",
    )
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(refused(409, &ana, &again).await, "conflict");
    assert_eq!(messages().await, 4);
    app.close().await;
}

/// Everything of the server but the model, with this ceiling for each account.
fn web_with(pool: &PgPool, model: Arc<dyn Model>, account: i64) -> Router {
    let mut chat = assistant_on().unwrap();
    chat.model = model;
    chat.config.ceilings.account = account;
    web_of(pool, chat)
}

fn web_of(pool: &PgPool, chat: Chat) -> Router {
    let (auth, customers) = contexts(pool);
    let limits = UploadLimits::default();
    showing_the_active_account(http::router(
        pool.clone(),
        auth,
        customers,
        Some(chat),
        roomy(),
        limits,
        BodyLimits::default(),
    ))
}

#[sqlx::test(migrations = false)]
async fn a_tool_called_by_the_route_reads_the_api_and_the_limit_may_come_halfway(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = account(&pool, &web, Person::ana(&pool).await, "Azul").await;
    let session = ana.person.sign_in(&web).await;
    turn_on(&web, &session).await;
    let mut inputs = every_input(&ana).into_iter();
    let (_, input) = inputs.find(|(name, _)| *name == "read_contact").unwrap();
    let question = json!({ "question": "Pergunta inventada" });
    let ask = async |ceiling: i64| {
        let model = Arc::new(OneTool {
            pool: pool.clone(),
            name: "read_contact".into(),
            input: input.clone(),
            hangs: false,
            found: Mutex::default(),
        });
        let web = web_with(&app, model.clone(), ceiling);
        let (status, _, lines) = ask_by_the_route(&web, &session, &question).await;
        assert_eq!(status, 200, "{lines:?}");
        let found = *model.found.lock().unwrap();
        let kinds: Vec<_> = lines.iter().map(|line| line["type"].clone()).collect();
        (kinds, lines, found)
    };

    // Each send reserves 10, and there are two.
    let (kinds, lines, found) = ask(20).await;
    let (is_error, audited, linked) = found.unwrap();
    assert_eq!((is_error, audited), (false, 1));
    assert!(linked > 0);
    assert_eq!(kinds, ["started", "consulting", "lines", "done"]);
    assert_eq!(lines[1]["subject"], "contacts");
    assert_eq!(lines[2]["text"], "Primeira linha.\n");
    assert_eq!(lines[3]["is_stored"], true);

    let (kinds, lines, found) = ask(39).await;
    assert_eq!(found, None);
    assert_eq!(kinds, ["started", "consulting", "error"]);
    assert_eq!(lines[2]["code"], "monthly_limit_reached");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_limit_reached_before_the_question_answers_429_and_stores_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    turn_on(&web, &session).await;
    let question = json!({ "question": "Pergunta inventada" });
    // One question that spent the whole month of the account, and then 29 more on the same day.
    for (questions, code, longest_wait) in [
        (1, "monthly_limit_reached", 31 * 86_400),
        (29, "daily_limit_reached", 86_400),
    ] {
        for _ in 0..questions {
            sqlx::query(
                "INSERT INTO assistant.model_calls (id, workspace_id, user_id, answer_id, model, \
                 business_day, reserved_micros, started_at) VALUES ($1, $2, $3, $1, 'invented', \
                 (now() AT TIME ZONE 'America/Sao_Paulo')::date, 5000000, now())",
            )
            .bind(Uuid::now_v7())
            .bind(ana.workspace_id)
            .bind(ana.user_id)
            .execute(&pool)
            .await
            .unwrap();
        }
        let response = send_by_the_route(&web, &session, &question).await;
        assert_eq!(response.status(), 429);
        let wait = response.headers()[header::RETRY_AFTER].to_str().unwrap();
        let wait: i64 = wait.parse().unwrap();
        assert!((1..=longest_wait).contains(&wait), "{code} {wait}");
        let body = to_bytes(response.into_body(), 100_000).await.unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"]["code"], code);
    }
    let stored: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM assistant.conversations), \
         (SELECT count(*) FROM assistant.messages), \
         (SELECT count(*) FROM assistant.model_calls)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, (0, 0, 30));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_server_that_stops_ends_the_answer_and_charges_it_as_one_the_person_stopped(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let (stop, stopping) = watch::channel(false);
    let hanging = two_lines(true);
    let web = web_of(
        &app,
        Chat {
            model: hanging.clone(),
            stopping,
            ..assistant_on().unwrap()
        },
    );
    let ana = Person::ana(&pool).await.sign_in(&web).await;
    turn_on(&web, &ana).await;
    let question = json!({ "question": "Pergunta parada" });
    let asked = ask_by_the_route(&web, &ana, &question);
    let stopped = async {
        while !*hanging.has_said.lock().unwrap() {
            tokio::task::yield_now().await;
        }
        stop.send_replace(true);
    };
    let ((status, _, lines), ()) = tokio::join!(asked, stopped);

    assert_eq!(status, 200);
    let kinds: Vec<_> = lines.iter().map(|line| line["type"].clone()).collect();
    assert_eq!(kinds, ["started", "lines", "error"]);
    assert_eq!(lines[2]["code"], "answer_cut");
    let kept: (String, bool) = sqlx::query_as(
        "SELECT body, is_interrupted FROM assistant.messages WHERE author = 'assistant'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, ("Primeira linha.\n".into(), true));
    let charged: Option<i64> =
        sqlx::query_scalar("SELECT charged_micros FROM assistant.model_calls")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(charged, Some(7));
    app.close().await;
}

/// Asks for a customer, stops the server while the model writes and gives what the page received
/// and what stayed: the answers and the charges. `anonymize` erases the customer at the same time.
async fn stopped_after_reading_a_customer(
    pool: &PgPool,
    anonymize: bool,
) -> (Vec<Value>, Vec<(String, bool)>, Vec<Option<i64>>) {
    let app = app_role_pool(pool).await;
    let web = router(app.clone());
    let ana = account(pool, &web, Person::ana(pool).await, "Azul").await;
    let session = ana.person.sign_in(&web).await;
    turn_on(&web, &session).await;
    let mut inputs = every_input(&ana).into_iter();
    let (_, input) = inputs.find(|(name, _)| *name == "read_contact").unwrap();
    let id: Uuid = input["id"].as_str().unwrap().parse().unwrap();
    let model = Arc::new(OneTool {
        pool: pool.clone(),
        name: "read_contact".into(),
        input,
        hangs: true,
        found: Mutex::default(),
    });
    let (stop, stopping) = watch::channel(false);
    let asking = web_of(
        &app,
        Chat {
            model: model.clone(),
            stopping,
            ..assistant_on().unwrap()
        },
    );
    let question = json!({ "question": "Pergunta inventada" });
    let asked = ask_by_the_route(&asking, &session, &question);
    let stopped = async {
        while model.found.lock().unwrap().is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        if !anonymize {
            stop.send_replace(true);
            return;
        }
        // Both wait for the customer, the anonymization first.
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(id)
            .execute(&mut *held)
            .await
            .unwrap();
        let uri = format!("/api/contacts/{id}/anonymize");
        let erased = call(
            &web,
            &session,
            "POST",
            &uri,
            json!({ "name": "Cliente Azul" }),
        );
        let released = async {
            customer_ownership::wait_for_locks(pool, 1).await;
            stop.send_replace(true);
            customer_ownership::wait_for_locks(pool, 2).await;
            held.commit().await.unwrap();
        };
        let ((status, answer), ()) = tokio::join!(erased, released);
        assert_eq!(status, 204, "{answer}");
    };
    let ((status, _, lines), ()) = tokio::join!(asked, stopped);
    assert_eq!(status, 200);
    let answers = sqlx::query_as(
        "SELECT body, is_interrupted FROM assistant.messages WHERE author = 'assistant'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let charged =
        sqlx::query_scalar("SELECT charged_micros FROM assistant.model_calls ORDER BY started_at")
            .fetch_all(pool)
            .await
            .unwrap();
    app.close().await;
    (lines, answers, charged)
}

#[sqlx::test(migrations = false)]
async fn a_server_that_stops_after_a_customer_was_read_keeps_what_was_shown(pool: PgPool) {
    let (lines, answers, charged) = stopped_after_reading_a_customer(&pool, false).await;
    let kinds: Vec<_> = lines.iter().map(|line| line["type"].clone()).collect();
    assert_eq!(kinds, ["started", "consulting", "lines", "error"]);
    assert_eq!(lines[3]["code"], "answer_cut");
    assert_eq!(answers, [("Primeira linha.\n".to_string(), true)]);
    assert_eq!(charged, [None, Some(7)]);
}

#[sqlx::test(migrations = false)]
async fn a_customer_anonymized_while_the_server_stops_leaves_no_answer(pool: PgPool) {
    let (lines, answers, charged) = stopped_after_reading_a_customer(&pool, true).await;
    assert_eq!(lines.last().unwrap()["code"], "answer_cut");
    assert_eq!(answers, []);
    assert_eq!(charged, [None, Some(7)]);
}

#[sqlx::test(migrations = false)]
async fn a_question_sent_twice_is_asked_once_and_only_its_person_gets_the_answer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana_person = Person::ana(&pool).await;
    let ana = ana_person.sign_in(&web).await;
    let bia = Person::bia(&pool, "owner").await.sign_in(&web).await;
    turn_on(&web, &ana).await;
    turn_on(&web, &bia).await;
    let question = json!({ "action_id": Uuid::now_v7(), "question": "Pergunta inventada" });
    // Conversations, messages, calls that reached the model, and questions of the day.
    let stored = async || -> (i64, i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM assistant.conversations), \
             (SELECT count(*) FROM assistant.messages), \
             (SELECT count(*) FROM assistant.model_calls WHERE charged_micros IS DISTINCT FROM 0), \
             (SELECT count(DISTINCT answer_id) FROM assistant.model_calls)",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };

    let (one, other) = tokio::join!(
        ask_by_the_route(&web, &ana, &question),
        ask_by_the_route(&web, &ana, &question),
    );
    for (status, _, lines) in [&one, &other] {
        if *status == 409 {
            assert_eq!(lines[0]["error"]["code"], "answer_in_progress");
        } else {
            assert_eq!(
                (*status, &lines.last().unwrap()["type"]),
                (200, &json!("done"))
            );
        }
    }
    assert!(one.0 == 200 || other.0 == 200);
    assert_eq!(stored().await, (1, 2, 1, 1));

    // With no question left in the day.
    sqlx::query(
        "INSERT INTO assistant.model_calls (id, workspace_id, user_id, answer_id, model, \
         business_day, reserved_micros, started_at) \
         SELECT id, $1, $2, id, 'invented', (now() AT TIME ZONE 'America/Sao_Paulo')::date, 1, now() \
         FROM (SELECT gen_random_uuid() AS id FROM generate_series(1, 30)) AS ids",
    )
    .bind(ana_person.workspace_id)
    .bind(ana_person.user_id)
    .execute(&pool)
    .await
    .unwrap();
    let before = stored().await;
    let (status, _, again) = ask_by_the_route(&web, &ana, &question).await;
    assert_eq!(status, 200, "{again:?}");
    let kinds: Vec<_> = again.iter().map(|line| line["type"].clone()).collect();
    assert_eq!(kinds, ["started", "done"]);
    assert_eq!(again[0]["question"]["id"], question["action_id"]);
    assert_eq!(again[1]["answer"]["answer_to"], question["action_id"]);
    let answered = if one.0 == 200 { &one.2 } else { &other.2 };
    assert_eq!(again[1]["answer"], answered.last().unwrap()["answer"]);

    let mut changed = question.clone();
    changed["question"] = json!("Outra pergunta");
    let (status, _, refused) = ask_by_the_route(&web, &ana, &changed).await;
    assert_eq!(
        (status, &refused[0]["error"]["code"]),
        (409, &json!("conflict"))
    );
    assert_eq!(stored().await, before);

    let (status, _, refused) = ask_by_the_route(&web, &bia, &question).await;
    assert_eq!(
        (status, &refused[0]["error"]["code"]),
        (404, &json!("not_found"))
    );
    assert_eq!(stored().await, before);

    let id = again[0]["conversation_id"].as_str().unwrap();
    let uri = format!("/api/assistant/conversations/{id}");
    let (status, _) = call(&web, &ana, "DELETE", &uri, json!({})).await;
    assert_eq!(status, 204);
    let (status, _, refused) = ask_by_the_route(&web, &ana, &question).await;
    assert_eq!(
        (status, &refused[0]["error"]["code"]),
        (404, &json!("not_found"))
    );
    assert_eq!(stored().await, (0, 0, before.2, before.3));
    app.close().await;
}

/// Receives the question and stays writing, without a word.
#[derive(Default)]
struct Silent {
    asked: Mutex<usize>,
}

#[async_trait]
impl Model for Silent {
    async fn reply(
        &self,
        _: &[Turn],
        _: bool,
        on_told: &mut OnTold<'_>,
    ) -> Result<ModelReply, ModelError> {
        on_told(Told::Usage(Usage {
            input: 7,
            ..Default::default()
        }));
        *self.asked.lock().unwrap() += 1;
        std::future::pending().await
    }

    fn most(&self, _: &[Turn], _: bool) -> Result<i64, UseCaseError> {
        Ok(10)
    }

    fn price(&self, usage: Usage) -> i64 {
        usage.input
    }

    fn name(&self) -> &'static str {
        "invented-model"
    }
}

#[sqlx::test(migrations = false)]
async fn a_question_lost_before_any_line_is_not_asked_nor_charged_again(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let model = Arc::new(Silent::default());
    let web = web_of(
        &app,
        Chat {
            model: model.clone(),
            ..assistant_on().unwrap()
        },
    );
    let ana = Person::ana(&pool).await.sign_in(&web).await;
    turn_on(&web, &ana).await;
    let question = json!({ "action_id": Uuid::now_v7(), "question": "Pergunta inventada" });
    // Conversations, messages, calls to the model, questions of the day and what is spent.
    let stored = async || -> (i64, i64, i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM assistant.conversations), \
             (SELECT count(*) FROM assistant.messages), count(*), count(DISTINCT answer_id), \
             coalesce(sum(coalesce(charged_micros, reserved_micros)), 0)::bigint \
             FROM assistant.model_calls",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };

    let response = send_by_the_route(&web, &ana, &question).await;
    assert_eq!(response.status(), 200);
    while *model.asked.lock().unwrap() == 0 {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(stored().await, (1, 1, 1, 1, 10));
    drop(response);
    // What was reserved becomes what was used: the last thing that a stopped answer writes.
    for _ in 0..100 {
        if stored().await.4 == 7 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(stored().await, (1, 1, 1, 1, 7));

    let response = send_by_the_route(&web, &ana, &question).await;
    assert_eq!(response.status(), 409);
    let body = to_bytes(response.into_body(), 100_000).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["error"]["code"], "answer_in_progress");
    assert_eq!(*model.asked.lock().unwrap(), 1);
    assert_eq!(stored().await, (1, 1, 1, 1, 7));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_text_is_improved_with_the_chat_off_and_only_its_spend_is_stored(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router(app.clone())).await;
    let uri = "/api/assistant/text-improvements";
    let body = json!({ "field": "presentation", "text": "Texto inventado" });
    // Conversations, messages, events, calls to the model, and what they cost.
    let stored = async || -> (i64, i64, i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM assistant.conversations), \
             (SELECT count(*) FROM assistant.messages), (SELECT count(*) FROM kernel.outbox), \
             count(*), coalesce(sum(coalesce(charged_micros, reserved_micros)), 0)::bigint \
             FROM assistant.model_calls",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = stored().await;

    let mut elsewhere = assistant_on().unwrap();
    elsewhere.config.workspaces = assistant::Workspaces::Only(vec![Uuid::now_v7()]);
    let (auth, customers) = contexts(&app);
    let without_the_key = showing_the_active_account(http::router(
        app.clone(),
        auth,
        customers,
        None::<Chat>,
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ));
    for web in [without_the_key, web_of(&app, elsewhere)] {
        let (status, answer) = call(&web, &session, "POST", uri, body.clone()).await;
        assert_eq!(status, 404, "{answer}");
    }

    let web = web_with(&app, two_lines(false), 16);
    for invalid in [
        json!({ "field": "presentation", "text": " " }),
        json!({ "field": "presentation", "text": "é".repeat(2_001) }),
        json!({ "field": "presentation", "text": "CPF 529.982.247-25" }),
        json!({ "field": "agency", "text": "Texto inventado" }),
    ] {
        let (status, answer) = call(&web, &session, "POST", uri, invalid).await;
        assert_eq!(status, 422, "{answer}");
    }
    assert_eq!(stored().await, before);

    let (status, answer) = call(&web, &session, "POST", uri, body.clone()).await;
    assert_eq!(status, 200, "{answer}");
    let improved = json!({ "data": { "text": "Primeira linha.\nLigue 62 98888-0002" } });
    assert_eq!(answer, improved);
    assert_eq!(stored().await, (0, 0, before.2, 1, 7));

    // The first one cost 7, and each reserves 10.
    let (status, answer) = call(&web, &session, "POST", uri, body).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (429, &json!("monthly_limit_reached"))
    );
    assert_eq!(stored().await, (0, 0, before.2, 1, 7));
    app.close().await;
}
