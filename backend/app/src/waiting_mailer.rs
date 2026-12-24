use std::sync::Arc;

use async_trait::async_trait;
use auth::{EmailGateway, EmailMessage};
use customers::{WaitingEmail, WaitingMailer};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct EmailWaitingMailer {
    pub pool: PgPool,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
    pub alert_email: Option<String>,
}

#[async_trait]
impl WaitingMailer for EmailWaitingMailer {
    async fn send(&self, email: &WaitingEmail) -> Result<(), UseCaseError> {
        let to: String =
            sqlx::query_scalar("SELECT email FROM auth.users WHERE id = $1 AND deleted_at IS NULL")
                .bind(email.user_id)
                .fetch_optional(&self.pool)
                .await?
                .ok_or(UseCaseError::NotFound("user"))?;
        let day = email.last_day;
        let day = format!(
            "{:02}/{:02}/{}",
            day.day(),
            u8::from(day.month()),
            day.year()
        );
        let waiting = match email.customers {
            1 => "1 cliente que você trouxe espera".to_string(),
            many => format!("{many} clientes que você trouxe esperam"),
        };
        let message = EmailMessage {
            id: email.id,
            to,
            subject: "Clientes esperam por você no Imobflix".into(),
            text: format!(
                "Você saiu de uma imobiliária, e {waiting} por você no Imobflix.\n\n\
                 CPF ou CNPJ, RG, endereço, data de nascimento, estado civil, profissão e arquivos \
                 ficam guardados até o fim do dia {day}. Depois são apagados, e não dá para desfazer. \
                 Nome, contato, negócios e histórico continuam guardados.\n\n\
                 Para receber tudo, crie a sua conta individual até essa data. É grátis:\n{}/criar-conta\n",
                self.web_url
            ),
        };
        self.email_gateway.send(&message).await
    }

    async fn alert(&self, people: i64) -> Result<(), UseCaseError> {
        let to = self.alert_email.clone().ok_or_else(|| {
            UseCaseError::ExternalService("there is no address for alerts".into())
        })?;
        let message = EmailMessage {
            id: Uuid::now_v7(),
            to,
            subject: "Imobflix: aviso sobre clientes que esperam não foi enviado".into(),
            text: format!(
                "O aviso de que há clientes esperando não saiu hoje. Pessoas sem aviso: {people}.\n\n\
                 Os documentos desses clientes têm prazo e são apagados mesmo sem o aviso, no máximo \
                 30 dias depois do fim. Procure \"was not reached\" nos registros da API para ver \
                 quem é e o motivo.\n"
            ),
        };
        self.email_gateway.send(&message).await
    }
}
