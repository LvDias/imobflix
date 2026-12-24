use assistant::{Answer, AskRequest, AssistantContext, Model, ModelReply, ReplyEnd, ToolUse, Turn};
use async_trait::async_trait;

use super::assistant_locks::{contexts, session_of};
use super::assistant_reading::{account, api, every_input};
use super::*;
use crate::assistant_chat::{ApiTools, SignedInSession, definitions};
use crate::assistant_members::AuthAssistantMembers;
use crate::assistant_records::AccountRecords;

/// Asks for one tool and, when its result arrives, looks at what is already stored.
struct OneTool {
    pool: PgPool,
    name: String,
    input: Value,
    found: Mutex<Option<(bool, i64, i64)>>,
}

#[async_trait]
impl Model for OneTool {
    async fn reply(&self, turns: &[Turn], _: bool) -> Result<ModelReply, UseCaseError> {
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
        .await?;
        *self.found.lock().unwrap() = Some((results[0].is_error, audited, linked));
        Ok(reply("Pronto", vec![], ReplyEnd::Complete))
    }
}

#[sqlx::test(migrations = false)]
async fn each_tool_is_linked_and_audited_before_the_model_sees_its_result(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = account(&pool, &web, Person::ana(&pool).await, "Azul").await;
    let session = ana.person.sign_in(&web).await;
    let on = json!({ "enabled": true, "text_version": 1 });
    let (status, _) = call(&web, &session, "PUT", "/api/assistant", on).await;
    assert_eq!(status, 200);
    let text = json!({ "text_version": 1 });
    let (status, _) = call(&web, &session, "POST", "/api/assistant/acceptances", text).await;
    assert_eq!(status, 204);

    let (auth, _) = contexts(&pool);
    let members = Arc::new(AuthFinanceMembers(auth.clone()));
    let context = AssistantContext {
        pool: pool.clone(),
        config: assistant_on(),
        members: Arc::new(AuthAssistantMembers(auth.clone())),
        records: Arc::new(AccountRecords {
            pool: pool.clone(),
            finance: FinanceContext::new(pool.clone(), members),
        }),
    };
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
            found: Mutex::default(),
        });
        let request = AskRequest {
            conversation_id: None,
            question: "Pergunta inventada".into(),
        };
        let ask = context.ask(tools.clone(), model.clone());
        let asked = ask.handle(&signed_in(workspace_id).await, request).await;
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
