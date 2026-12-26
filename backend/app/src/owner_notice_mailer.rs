use std::sync::Arc;

use async_trait::async_trait;
use auth::{EmailGateway, EmailMessage};
use customers::{ErasureEmail, OwnerNoticeEmail, OwnerNoticeMailer};
use shared_kernel::UseCaseError;
use sqlx::PgPool;

use crate::waiting_mailer::id_of;

pub struct EmailOwnerNoticeMailer {
    pub pool: PgPool,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
    /// Whether the agencies have properties, which the notices are then about too.
    pub has_properties: bool,
}

impl EmailOwnerNoticeMailer {
    async fn deliver(
        &self,
        email: &OwnerNoticeEmail,
        subject: &str,
        path: &str,
        text: impl FnOnce(&str, &str) -> String + Send,
    ) -> Result<(), UseCaseError> {
        let (to, account): (String, String) = sqlx::query_as(
            "SELECT u.email, w.name FROM auth.members m JOIN auth.users u ON u.id = m.user_id \
             JOIN auth.workspaces w ON w.id = m.workspace_id \
             WHERE m.id = $1 AND m.workspace_id = $2 AND m.deleted_at IS NULL \
             AND u.deleted_at IS NULL",
        )
        .bind(email.member_id)
        .bind(email.workspace_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(UseCaseError::NotFound("member"))?;
        let link = format!("{}{path}?conta={}", self.web_url, email.workspace_id);
        let message = EmailMessage {
            id: id_of(&format!("{} {to}", email.id)),
            takes_replies: true,
            to,
            subject: subject.into(),
            text: format!(
                "{}\nO Imobflix nunca pede sua senha ou código por e-mail.\n",
                text(&account, &link)
            ),
        };
        self.email_gateway.send(&message).await
    }
}

#[async_trait]
impl OwnerNoticeMailer for EmailOwnerNoticeMailer {
    async fn send(&self, email: &OwnerNoticeEmail) -> Result<(), UseCaseError> {
        let (subject, about) = match self.has_properties {
            true => (
                "Avisos sobre clientes e imóveis",
                "clientes que você trouxe, imóveis seus ou pedidos sobre eles",
            ),
            false => (
                "Avisos sobre clientes",
                "clientes que você trouxe ou sobre pedidos para mudar quem trouxe um cliente ou \
                 apagar dados dele",
            ),
        };
        self.deliver(email, subject, "/clientes/avisos", |account, link| {
            format!(
                "Na conta {account}, há avisos novos sobre {about}.\n\n\
                 Veja em:\n{link}\n\n\
                 Você recebe no máximo um e-mail destes por dia em cada conta.\n"
            )
        })
        .await
    }

    async fn send_erasure(&self, email: &ErasureEmail) -> Result<(), UseCaseError> {
        let until = email.contest_until;
        let (day, month) = (until.day(), u8::from(until.month()));
        let until = format!("{day:02}/{month:02}/{}", until.year());
        let subject = format!("Conteste até {day:02}/{month:02}: dados de um cliente");
        self.deliver(&email.to, &subject, "/clientes/apagamentos", |account, link| {
            format!(
                "Na conta {account}, pediram para apagar dados de um cliente que você trouxe.\n\n\
                 Você pode contestar até o fim do dia {until}. Se não contestar, os dados são \
                 apagados depois dessa data, quando nada mais obrigar a guardá-los, e não dá para desfazer.\n\n\
                 Veja em:\n{link}\n\n\
                 Responder a este e-mail não vale como contestação. Responda só pelo link.\n"
            )
        })
        .await
    }
}
