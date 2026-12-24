use async_trait::async_trait;
use serde_json::Value;
use shared_kernel::UseCaseError;
use time::Date;

use crate::enterprise::entities::Usage;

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
    /// The blocks of a reply of this same answer, sent back exactly as they came, with what it
    /// was said to have written, reasoning included.
    Reply {
        blocks: Vec<Value>,
        output_tokens: Option<i64>,
    },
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Told<'a> {
    Text(&'a str),
    /// First without the output, when the reply begins, and whole when it ends.
    Usage(Usage),
}

/// Receives each thing the model tells as it arrives.
pub type OnTold<'a> = dyn FnMut(Told<'_>) + Send + 'a;

#[derive(Debug, Clone, PartialEq)]
pub struct ModelError {
    pub reason: String,
    /// Only a request that never left, or was refused without running, is known to be free.
    pub is_free: bool,
}

#[async_trait]
pub trait Model: Send + Sync {
    /// Dropping the future stops the reply.
    async fn reply(
        &self,
        turns: &[Turn],
        may_use_tools: bool,
        on_told: &mut OnTold<'_>,
    ) -> Result<ModelReply, ModelError>;

    /// The most this request can cost, in millionths of a dollar, never less than its real cost.
    fn most(&self, turns: &[Turn], may_use_tools: bool) -> Result<i64, UseCaseError>;

    fn price(&self, usage: Usage) -> i64;

    fn name(&self) -> &'static str;
}
