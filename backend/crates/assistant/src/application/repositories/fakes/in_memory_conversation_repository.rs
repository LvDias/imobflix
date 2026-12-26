use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{ConversationRepository, Stored, Writer};
use crate::enterprise::entities::{Author, Conversation, LinkedRecord, Message};

#[derive(Default)]
pub struct InMemoryConversationRepository {
    conversations: Mutex<Vec<(Writer, Conversation, Vec<Message>)>>,
    pub consulted: Mutex<Vec<OutboxEvent>>,
    pub fails_to_link: Mutex<bool>,
    pub is_anonymized: Mutex<bool>,
}

impl InMemoryConversationRepository {
    fn with<T>(
        &self,
        writer: Writer,
        id: Uuid,
        read: impl FnOnce(&mut Conversation, &mut Vec<Message>) -> T,
    ) -> Option<T> {
        let mut rows = self.conversations.lock().unwrap();
        rows.iter_mut()
            .find(|(owner, conversation, _)| *owner == writer && conversation.id == id)
            .map(|(_, conversation, messages)| read(conversation, messages))
    }

    fn has_message(&self, id: Uuid) -> bool {
        let rows = self.conversations.lock().unwrap();
        let mut messages = rows.iter().flat_map(|(_, _, messages)| messages);
        messages.any(|message| message.id == id)
    }
}

#[async_trait]
impl ConversationRepository for InMemoryConversationRepository {
    async fn list(
        &self,
        writer: Writer,
        page: PageRequest,
    ) -> Result<(Vec<Conversation>, u64), UseCaseError> {
        let rows = self.conversations.lock().unwrap();
        let mine: Vec<_> = rows
            .iter()
            .filter(|(owner, _, _)| *owner == writer)
            .map(|(_, conversation, _)| conversation.clone())
            .collect();
        let total = mine.len() as u64;
        let (skip, take) = (page.offset() as usize, page.limit() as usize);
        Ok((mine.into_iter().skip(skip).take(take).collect(), total))
    }

    async fn find(&self, writer: Writer, id: Uuid) -> Result<Option<Conversation>, UseCaseError> {
        Ok(self.with(writer, id, |conversation, _| conversation.clone()))
    }

    async fn messages(&self, writer: Writer, id: Uuid) -> Result<Vec<Message>, UseCaseError> {
        let messages = self.with(writer, id, |_, messages| messages.clone());
        Ok(messages.unwrap_or_default())
    }

    async fn conversation_of(
        &self,
        writer: Writer,
        question_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let is_it =
            |message: &Message| message.id == question_id && message.author == Author::Person;
        let rows = self.conversations.lock().unwrap();
        let mut mine = rows.iter().filter(|(owner, _, _)| *owner == writer);
        let found = mine.find(|(_, _, messages)| messages.iter().any(is_it));
        Ok(found.map(|(_, conversation, _)| conversation.id))
    }

    async fn start(
        &self,
        writer: Writer,
        question: &Message,
    ) -> Result<Option<Uuid>, UseCaseError> {
        if self.has_message(question.id) {
            return Ok(None);
        }
        let conversation = Conversation {
            id: Uuid::now_v7(),
            created_at: question.created_at,
            last_message_at: question.created_at,
            records: Vec::new(),
        };
        let id = conversation.id;
        let row = (writer, conversation, vec![question.clone()]);
        self.conversations.lock().unwrap().push(row);
        Ok(Some(id))
    }

    async fn link(
        &self,
        writer: Writer,
        id: Uuid,
        records: &[LinkedRecord],
        consulted: &OutboxEvent,
    ) -> Result<Stored, UseCaseError> {
        if *self.fails_to_link.lock().unwrap() {
            return Err(UseCaseError::Internal("the database is down".into()));
        }
        self.consulted.lock().unwrap().push(consulted.clone());
        let linked = self.with(writer, id, |conversation, _| {
            conversation.records.extend(records);
        });
        Ok(linked.map_or(Stored::Erased, |()| Stored::Yes))
    }

    async fn add(
        &self,
        writer: Writer,
        id: Uuid,
        message: &Message,
    ) -> Result<Stored, UseCaseError> {
        if *self.is_anonymized.lock().unwrap() {
            return Ok(Stored::Anonymized);
        }
        if self.has_message(message.id) {
            return Ok(Stored::Repeated);
        }
        let added = self.with(writer, id, |_, messages| messages.push(message.clone()));
        Ok(added.map_or(Stored::Erased, |()| Stored::Yes))
    }

    async fn erase(&self, writer: Writer, id: Uuid) -> Result<bool, UseCaseError> {
        let mut rows = self.conversations.lock().unwrap();
        let before = rows.len();
        rows.retain(|(owner, conversation, _)| *owner != writer || conversation.id != id);
        Ok(rows.len() < before)
    }
}
