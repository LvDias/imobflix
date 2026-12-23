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

impl EmailOwnerNoticeMailer {
    async fn deliver(
        &self,
        email: &OwnerNoticeEmail,
        subject: &str,
        text: impl FnOnce(&str, &str) -> String + Send,
    ) -> Result<(), UseCaseError> {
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
        let link = format!(
            "{}/clientes/avisos?conta={}",
            self.web_url, email.workspace_id
        );
        let message = EmailMessage {
            id: email.id,
            to,
            subject: subject.into(),
            text: text(&account, &link),
        };
        self.email_gateway.send(&message).await
    }
}

#[async_trait]
impl OwnerNoticeMailer for EmailOwnerNoticeMailer {
    async fn send(&self, email: &OwnerNoticeEmail) -> Result<(), UseCaseError> {
        self.deliver(email, "Avisos sobre clientes", |account, link| {
            format!(
                "Na conta {account}, há avisos novos sobre clientes que você trouxe ou sobre \
                 pedidos para mudar quem trouxe um cliente.\n\n\
                 Veja em:\n{link}\n\n\
                 Você recebe no máximo um e-mail destes por dia em cada conta.\n"
            )
        })
        .await
    }

    async fn send_erasure(&self, email: &OwnerNoticeEmail) -> Result<(), UseCaseError> {
        self.deliver(
            email,
            "Pedido para apagar dados de um cliente",
            |account, link| {
                format!(
                    "Na conta {account}, pediram para apagar dados de um cliente que você trouxe. \
                 O prazo para contestar já está correndo.\n\n\
                 Veja em:\n{link}\n"
                )
            },
        )
        .await
    }
}
