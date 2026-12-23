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
             WHERE u.id = $1 AND w.id = $2",
        )
        .bind(email.user_id)
        .bind(email.workspace_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(UseCaseError::NotFound("user"))?;
        let lines: String = email.charges.iter().map(line).collect();
        let message = EmailMessage {
            id: email.id,
            to,
            subject: "Cobranças para pagar".into(),
            text: format!(
                "Estas cobranças da conta {account} precisam da sua atenção:\n\n\
                 {lines}\n\
                 Veja os detalhes e registre os pagamentos em:\n{}/financeiro/avisos?conta={}\n\n\
                 Você recebe este aviso uma vez por dia, até o pagamento ser registrado.\n",
                self.web_url, email.workspace_id
            ),
        };
        self.email_gateway.send(&message).await
    }
}

fn line(charge: &ChargeNoticeLine) -> String {
    let name: Vec<&str> = charge.name.split_whitespace().collect();
    let (verb, state) = if charge.is_late {
        ("venceu", "Atrasado")
    } else {
        ("vence", "Avisar")
    };
    let date = charge.due_date;
    format!(
        "- {}: {verb} em {:02}/{:02}/{} ({state})\n",
        name.join(" "),
        date.day(),
        u8::from(date.month()),
        date.year()
    )
}
