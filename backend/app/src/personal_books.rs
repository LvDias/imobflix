use assistant::are_personal_books_on;
use async_trait::async_trait;
use auth::AuthContext;
use finance::PersonalBooksInChat;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::assistant_members::AuthAssistantMembers;

pub struct AssistantPersonalBooks {
    pub pool: PgPool,
    pub auth: AuthContext,
}

#[async_trait]
impl PersonalBooksInChat for AssistantPersonalBooks {
    async fn is_on(&self, workspace_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
        let members = AuthAssistantMembers(self.auth.clone());
        are_personal_books_on(&self.pool, &members, workspace_id, user_id).await
    }
}
