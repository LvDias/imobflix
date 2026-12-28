use std::sync::Arc;

use assistant::{
    AssistantConfig, ChatSession, ChatSessions, ChatTools, Model, RecordKind, Subject, ToolAnswer,
    result_of,
};
use assistant_tools::{call, catalog, hide_numbers};
use async_trait::async_trait;
use auth::{AuthContext, Email};
use axum::Router;
use serde_json::{Value, json};
use shared_kernel::{Actor, SignedInUser, UseCaseError};
use uuid::Uuid;

use crate::shutdown::Stopping;

/// The chat of this server. Without it every route of the chat answers 404.
#[derive(Clone)]
pub struct Chat {
    pub config: AssistantConfig,
    pub model: Arc<dyn Model>,
    pub improver: Arc<dyn Model>,
    pub alert_email: Option<Email>,
    pub stopping: Stopping,
}

pub struct SignedInSessions(pub AuthContext);

impl ChatSessions for SignedInSessions {
    fn open(&self, user: SignedInUser, workspace_id: Uuid) -> Box<dyn ChatSession> {
        Box::new(SignedInSession {
            auth: self.0.clone(),
            user,
            workspace_id,
        })
    }
}

pub struct SignedInSession {
    pub auth: AuthContext,
    pub user: SignedInUser,
    pub workspace_id: Uuid,
}

#[async_trait]
impl ChatSession for SignedInSession {
    async fn actor(&self) -> Result<Actor, UseCaseError> {
        self.auth
            .assistant_actor(&self.user, self.workspace_id)
            .await
    }
}

/// `api` is closed by `channel_routes`, nested in `/api`: only the open routes answer.
pub struct ApiTools {
    pub api: Router,
}

#[async_trait]
impl ChatTools for ApiTools {
    async fn call(&self, actor: &Actor, name: &str, input: &Value) -> Option<ToolAnswer> {
        let tool = catalog().into_iter().find(|tool| tool.name == name)?;
        let answer = call(&self.api, actor.clone(), &tool, input).await;
        let result = result_of(&answer);
        let has_failed = answer.is_err();
        let ids = tool.record_ids(input, answer.as_ref().unwrap_or(&Value::Null));
        let records = [
            (RecordKind::Contact, ids.contacts),
            (RecordKind::Deal, ids.deals),
            (RecordKind::Book, ids.books),
        ];
        let records = records
            .into_iter()
            .flat_map(|(kind, ids)| ids.into_iter().map(move |id| (kind, id)));
        Some(ToolAnswer {
            tool: tool.name,
            is_finance: tool.is_finance(),
            result,
            has_failed,
            records: records.collect(),
            content: answer.unwrap_or_else(|error| json!(explained(&error))),
        })
    }

    fn subject(&self, name: &str) -> Option<Subject> {
        let tool = catalog().into_iter().find(|tool| tool.name == name)?;
        Some(match tool.name {
            "list_follow_ups" => Subject::FollowUps,
            "list_stages" | "list_deals" | "read_deal" => Subject::Deals,
            "list_charge_notices" => Subject::Charges,
            "read_budgets" => Subject::Budgets,
            _ if tool.is_finance() => Subject::Finance,
            _ => Subject::Contacts,
        })
    }

    fn hide_numbers(&self, text: &str) -> String {
        hide_numbers(text)
    }
}

pub fn definitions() -> Vec<Value> {
    let definition = |tool: &assistant_tools::Tool| {
        json!({
            "name": tool.name,
            "description": tool.description,
            "input_schema": tool.input_schema(),
        })
    };
    catalog().iter().map(definition).collect()
}

fn explained(error: &UseCaseError) -> String {
    match error {
        UseCaseError::Validation { field, message } => {
            format!("{}: {message}", field.as_deref().unwrap_or("input"))
        }
        UseCaseError::NotFound(_) => "Não existe, ou a pessoa não tem acesso.".into(),
        UseCaseError::Forbidden | UseCaseError::Unauthorized => {
            "A pessoa não tem acesso a isto.".into()
        }
        _ => "A consulta falhou.".into(),
    }
}
