use async_trait::async_trait;
use serde_json::Value;
use shared_kernel::UseCaseError;
use time::Date;

#[derive(Debug, Clone, PartialEq)]
pub struct ToolUse {
    pub id: String,
    pub name: String,
    pub input: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    pub tool_use_id: String,
    pub content: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Turn {
    Today(Date),
    Person(String),
    Assistant(String),
    /// The blocks of a reply of this same answer, sent back exactly as they came.
    Reply(Vec<Value>),
    Results(Vec<ToolResult>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyEnd {
    Complete,
    Tools,
    Refused,
    Cut,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelReply {
    pub blocks: Vec<Value>,
    pub text: String,
    pub tool_uses: Vec<ToolUse>,
    pub end: ReplyEnd,
}

/// Receives each piece of the text as it arrives.
pub type OnText<'a> = dyn FnMut(&str) + Send + 'a;

#[async_trait]
pub trait Model: Send + Sync {
    /// Dropping the future stops the reply.
    async fn reply(
        &self,
        turns: &[Turn],
        may_use_tools: bool,
        on_text: &mut OnText<'_>,
    ) -> Result<ModelReply, UseCaseError>;
}
