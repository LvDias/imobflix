use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use super::ChangedContact;
use crate::application::gateways::{EmailGateway, EmailMessage};
use crate::enterprise::value_objects::ContactChannel;

pub struct SendContactNoticeRequest {
    pub changed: ChangedContact,
}

pub struct SendContactNoticeUseCase {
    pub email_gateway: Arc<dyn EmailGateway>,
}

impl SendContactNoticeUseCase {
    pub async fn handle(&self, request: SendContactNoticeRequest) -> Result<(), UseCaseError> {
        let changed = request.changed;
        let at = clock::business_time(changed.at);
        let (subject, what, advice) = match changed.channel {
            ContactChannel::Email => (
                "Seu e-mail foi alterado",
                "O e-mail",
                "Este endereço não entra mais na sua conta. Se não foi você, fale com o suporte do Imobflix agora.",
            ),
            ContactChannel::Phone => (
                "Seu celular foi alterado",
                "O celular",
                "Se não foi você, crie uma nova senha agora em \"Esqueci minha senha\", na tela de entrada, e fale com o suporte do Imobflix.",
            ),
        };
        self.email_gateway
            .send(&EmailMessage {
                id: Uuid::now_v7(),
                to: changed.notified_email.address().to_string(),
                subject: subject.into(),
                text: format!(
                    "{what} do seu acesso ao Imobflix foi alterado em {:02}/{:02}/{} às {:02}:{:02} (horário de Brasília).\n\n\
                     Se foi você, não precisa fazer nada.\n\n\
                     {advice}\n\n\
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
    async fn the_notice_says_what_changed_and_when_in_sao_paulo() {
        let email_gateway = Arc::new(InMemoryEmailGateway::default());
        let use_case = SendContactNoticeUseCase {
            email_gateway: email_gateway.clone(),
        };
        for channel in [ContactChannel::Email, ContactChannel::Phone] {
            let changed = ChangedContact {
                channel,
                notified_email: Email::parse("ana@example.com").unwrap(),
                at: datetime!(2027-01-01 02:05 UTC),
            };
            use_case
                .handle(SendContactNoticeRequest { changed })
                .await
                .unwrap();
        }

        let sent = email_gateway.sent();
        assert_eq!(sent[0].subject, "Seu e-mail foi alterado");
        assert_eq!(sent[1].subject, "Seu celular foi alterado");
        assert_ne!(sent[0].id, sent[1].id);
        for message in sent {
            assert_eq!(message.to, "ana@example.com");
            assert!(message.text.contains("31/12/2026 às 23:05"));
        }
    }
}
