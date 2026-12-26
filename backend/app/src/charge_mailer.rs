use std::sync::Arc;

use async_trait::async_trait;
use auth::{EmailGateway, EmailMessage};
use finance::{ChargeMailer, ChargeNoticeEmail, ChargeNoticeLine};
use shared_kernel::UseCaseError;
use sqlx::PgPool;

pub struct EmailChargeMailer {
    pub pool: PgPool,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
}

#[async_trait]
impl ChargeMailer for EmailChargeMailer {
    async fn send(&self, email: &ChargeNoticeEmail) -> Result<(), UseCaseError> {
        let (to, account): (String, String) = sqlx::query_as(
            "SELECT u.email, w.name FROM auth.users u, auth.workspaces w \
             WHERE u.id = $1 AND w.id = $2 AND u.deleted_at IS NULL AND w.suspended_at IS NULL",
        )
        .bind(email.user_id)
        .bind(email.workspace_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(UseCaseError::NotFound("user"))?;
        let lines: String = email.charges.iter().map(line).collect();
        let message = EmailMessage {
            id: email.id,
            takes_replies: true,
            to,
            subject: "Lembrete do Imobflix: cobranças a vencer ou atrasadas".into(),
            text: format!(
                "Este é um lembrete das cobranças cadastradas na conta {account}. \
                 O Imobflix não está cobrando você e não recebe estes pagamentos.\n\n\
                 {lines}\n\
                 Já pagou? Registre em:\n{}/financeiro/avisos?conta={}\n\n\
                 Você recebe este e-mail como responsável por estas cobranças ou titular da conta: \
                 um por dia, até o pagamento ser registrado. \
                 Para parar antes, abra a cobrança e desmarque \"Avisar\".\n\n\
                 O Imobflix nunca pede sua senha ou código por e-mail.\n",
                self.web_url, email.workspace_id
            ),
        };
        self.email_gateway.send(&message).await
    }
}

fn line(charge: &ChargeNoticeLine) -> String {
    let name: Vec<&str> = charge.name.split_whitespace().collect();
    let (verb, late) = if charge.is_late {
        ("venceu", " (atrasada)")
    } else {
        ("vence", "")
    };
    let date = charge.due_date;
    format!(
        "- {}: {verb} em {:02}/{:02}/{}{late}\n",
        name.join(" "),
        date.day(),
        u8::from(date.month()),
        date.year()
    )
}
