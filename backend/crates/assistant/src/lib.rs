mod application;
mod context;
mod enterprise;
mod infra;

pub use application::consultation::{Consultation, result_of};
pub use application::members::{AssistantMember, AssistantMembers};
pub use application::ports::{
    ChatSession, ChatTools, Model, ModelReply, ReplyEnd, ToolAnswer, ToolResult, ToolUse, Turn,
};
pub use application::records::{AssistantRecords, RecordsLock};
pub use application::repositories::traits::{ConversationRepository, Stored, Writer};
pub use application::usecases::ask::{Answer, AskRequest, AskResponse, AskUseCase};
pub use context::{AssistantConfig, AssistantContext, Workspaces, are_personal_books_on};
pub use enterprise::entities::{
    Author, Conversation, ConversationStatus, LinkedRecord, Message, RecordKind,
};
pub use infra::anthropic::{Anthropic, MODEL};
pub use infra::http::{ApiDoc, router};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("assistant");
    migrator.dangerous_set_table_name("assistant._sqlx_migrations");
    migrator.run(pool).await
}
