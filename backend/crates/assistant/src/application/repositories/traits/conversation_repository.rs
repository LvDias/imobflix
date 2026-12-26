use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Conversation, LinkedRecord, Message};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Writer {
    pub workspace_id: Uuid,
    pub member_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    Yes,
    /// The id of the message is already of another one, maybe of somebody else.
    Repeated,
    Anonymized,
    Erased,
}

/// A conversation of somebody else answers like one that does not exist.
#[async_trait]
pub trait ConversationRepository: Send + Sync {
    async fn list(
        &self,
        writer: Writer,
        page: PageRequest,
    ) -> Result<(Vec<Conversation>, u64), UseCaseError>;

    async fn find(&self, writer: Writer, id: Uuid) -> Result<Option<Conversation>, UseCaseError>;

    async fn messages(&self, writer: Writer, id: Uuid) -> Result<Vec<Message>, UseCaseError>;

    /// The conversation of a question of this writer. The id of an answer is not one.
    async fn conversation_of(
        &self,
        writer: Writer,
        question_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError>;

    /// `None`, with nothing stored, when the id of the question is already of another message.
    async fn start(&self, writer: Writer, question: &Message)
    -> Result<Option<Uuid>, UseCaseError>;

    /// Linking again keeps the oldest reading: what was read first may still be in the texts.
    /// `consulted` is stored in the same transaction, and also when the conversation is gone.
    async fn link(
        &self,
        writer: Writer,
        id: Uuid,
        records: &[LinkedRecord],
        consulted: &OutboxEvent,
    ) -> Result<Stored, UseCaseError>;

    /// Stores nothing when somebody linked was anonymized after being read, not even a moment before.
    async fn add(
        &self,
        writer: Writer,
        id: Uuid,
        message: &Message,
    ) -> Result<Stored, UseCaseError>;

    async fn erase(&self, writer: Writer, id: Uuid) -> Result<bool, UseCaseError>;
}
