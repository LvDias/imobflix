use std::sync::Arc;

use assistant::SpendMailer;
use async_trait::async_trait;
use auth::{EmailGateway, EmailMessage};
use shared_kernel::UseCaseError;
use uuid::Uuid;

pub struct EmailSpendMailer {
    pub to: String,
    pub email_gateway: Arc<dyn EmailGateway>,
}

#[async_trait]
impl SpendMailer for EmailSpendMailer {
    async fn warn(&self, id: Uuid) -> Result<(), UseCaseError> {
        let message = EmailMessage {
            id,
            takes_replies: false,
            to: self.to.clone(),
            subject: "Ajuda com IA: 80% do teto do mês".into(),
            text: "A Ajuda com IA já usou 80% do teto deste mês, somando todas as contas.\n\n\
                   Quando o teto acabar, ninguém consegue fazer perguntas até o mês virar.\n\n\
                   Veja o gasto no Console da Anthropic. Para mudar o teto, troque \
                   ASSISTANT_MONTHLY_BUDGET_USD no EasyPanel e publique de novo.\n\n\
                   Este aviso sai uma vez por mês.\n"
                .into(),
        };
        self.email_gateway.send(&message).await
    }
}

#[cfg(test)]
mod tests {
    use auth::InMemoryEmailGateway;

    use super::*;

    #[tokio::test]
    async fn goes_to_the_address_of_the_configuration_and_names_no_account_or_amount() {
        let gateway = Arc::new(InMemoryEmailGateway::default());
        let mailer = EmailSpendMailer {
            to: "alertas@example.com".into(),
            email_gateway: gateway.clone(),
        };
        mailer.warn(Uuid::now_v7()).await.unwrap();
        let sent = gateway.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].to, "alertas@example.com");
        assert!(!sent[0].text.contains('$'));
    }
}
