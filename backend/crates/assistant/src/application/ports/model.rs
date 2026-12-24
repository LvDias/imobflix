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

#[async_trait]
pub trait Model: Send + Sync {
    async fn reply(&self, turns: &[Turn], may_use_tools: bool) -> Result<ModelReply, UseCaseError>;
}
