use async_trait::async_trait;
use serde_json::Value;
use shared_kernel::Actor;
use uuid::Uuid;

use crate::enterprise::entities::RecordKind;

#[derive(Debug, Clone, PartialEq)]
pub struct ToolAnswer {
    pub tool: &'static str,
    pub is_finance: bool,
    pub result: &'static str,
    pub has_failed: bool,
    pub records: Vec<(RecordKind, Uuid)>,
    pub content: Value,
}

/// What the screen says that the chat is looking up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Contacts,
    Deals,
    FollowUps,
    Finance,
    Charges,
    Budgets,
}

#[async_trait]
pub trait ChatTools: Send + Sync {
    /// `None` when there is no tool with this name, which came from the model.
    async fn call(&self, actor: &Actor, name: &str, input: &Value) -> Option<ToolAnswer>;

    fn subject(&self, name: &str) -> Option<Subject>;

    fn hide_numbers(&self, text: &str) -> String;
}
