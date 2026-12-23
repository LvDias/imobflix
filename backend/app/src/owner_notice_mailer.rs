use std::sync::Arc;

use async_trait::async_trait;
use auth::{EmailGateway, EmailMessage};
use customers::{OwnerNoticeEmail, OwnerNoticeMailer};
use shared_kernel::UseCaseError;
use sqlx::PgPool;

pub struct EmailOwnerNoticeMailer {
    pub pool: PgPool,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
}

#[async_trait]
impl OwnerNoticeMailer for EmailOwnerNoticeMailer {
    async fn send(&self, email: &OwnerNoticeEmail) -> Result<(), UseCaseError> {
        let (to, account): (String, String) = sqlx::query_as(
            "SELECT u.email, w.name FROM auth.members m JOIN auth.users u ON u.id = m.user_id \
             JOIN auth.workspaces w ON w.id = m.workspace_id \
             WHERE m.id = $1 AND m.workspace_id = $2 AND m.deleted_at IS NULL",
        )
        .bind(email.member_id)
        .bind(email.workspace_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(UseCaseError::NotFound("member"))?;
        let message = EmailMessage {
            id: email.id,
            to,
            subject: "Mudanças nos seus clientes".into(),
            text: format!(
                "Na conta {account}, outra pessoa fez mudanças em clientes que você trouxe ou em pedidos \
                 para mudar quem trouxe um cliente.\n\n\
                 Veja em:\n{}/clientes/avisos?conta={}\n\n\
                 Você recebe no máximo um e-mail destes por dia em cada conta.\n",
                self.web_url, email.workspace_id
            ),
        };
        self.email_gateway.send(&message).await
    }
}
