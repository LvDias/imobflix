mod application;
mod context;
mod enterprise;
mod infra;

pub use application::consultation::{Consultation, result_of};
pub use application::members::{AssistantMember, AssistantMembers};
pub use application::ports::{
    ChatSession, ChatSessions, ChatTools, Model, ModelError, ModelReply, OnTold, ReplyEnd,
    SpendMailer, Subject, Told, ToolAnswer, ToolResult, ToolUse, Turn,
};
pub use application::records::{AssistantRecords, RecordsLock};
pub use application::repositories::traits::{ConversationRepository, Stored, Writer};
pub use application::usecases::ask::{Answer, AnswerEvent, AskRequest, AskResponse, AskUseCase};
pub use context::{AssistantConfig, AssistantContext, Workspaces, are_personal_books_on};
pub use enterprise::entities::{
    Author, Ceilings, Conversation, ConversationStatus, LinkedRecord, Message, RecordKind,
    ScreenLink, Usage,
};
pub use infra::anthropic::{Anthropic, MODEL};
pub use infra::http::{ApiDoc, answer_lines, ask_router, router};
pub use infra::jobs::{clean_up, warn_of_spend};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("assistant");
    migrator.dangerous_set_table_name("assistant._sqlx_migrations");
    migrator.run(pool).await
}
