use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use super::ChangedPassword;
use crate::application::gateways::{EmailGateway, EmailMessage};

pub struct SendChangeNoticeRequest {
    pub changed: ChangedPassword,
}

pub struct SendChangeNoticeUseCase {
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
}

impl SendChangeNoticeUseCase {
    pub async fn handle(&self, request: SendChangeNoticeRequest) -> Result<(), UseCaseError> {
        let at = clock::business_time(request.changed.at);
        let web_url = &self.web_url;
        self.email_gateway
            .send(&EmailMessage {
                id: Uuid::now_v7(),
                to: request.changed.email.address().to_string(),
                subject: "Sua senha foi alterada".into(),
                text: format!(
                    "A senha do seu acesso ao Imobflix foi alterada em {:02}/{:02}/{} às {:02}:{:02} (horário de Brasília).\n\n\
                     Se foi você, não precisa fazer nada.\n\n\
                     Se não foi você, crie uma nova senha agora:\n{web_url}/recuperar-senha\n\n\
                     O Imobflix nunca pede sua senha ou código por e-mail.\n",
                    at.day(),
                    u8::from(at.month()),
                    at.year(),
                    at.hour(),
                    at.minute(),
                ),
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::application::gateways::InMemoryEmailGateway;
    use crate::enterprise::value_objects::Email;

    #[tokio::test]
    async fn the_notice_has_the_sao_paulo_time_the_recovery_address_and_its_own_id() {
        let email_gateway = Arc::new(InMemoryEmailGateway::default());
        let use_case = SendChangeNoticeUseCase {
            email_gateway: email_gateway.clone(),
            web_url: "https://imobflix.example".into(),
        };

        for _ in 0..2 {
            let changed = ChangedPassword {
                email: Email::parse("Ana.Silva@gmail.com").unwrap(),
                at: datetime!(2027-01-01 02:05 UTC),
            };
            use_case
                .handle(SendChangeNoticeRequest { changed })
                .await
                .unwrap();
        }

        let sent = email_gateway.sent();
        assert_eq!(sent.len(), 2);
        assert_ne!(sent[0].id, sent[1].id);
        assert_eq!(sent[0].to, "Ana.Silva@gmail.com");
        assert_eq!(sent[0].subject, "Sua senha foi alterada");
        assert!(sent[0].text.contains("31/12/2026 às 23:05"));
        assert!(
            sent[0]
                .text
                .contains("https://imobflix.example/recuperar-senha\n")
        );
    }
}
