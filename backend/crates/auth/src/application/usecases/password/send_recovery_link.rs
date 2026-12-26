use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use super::RECOVERY_TOKEN;
use crate::application::gateways::{EmailGateway, EmailMessage};
use crate::application::ports::Secrets;
use crate::application::repositories::traits::{PasswordRepository, UserRepository};
use crate::application::usecases::questions_to;
use crate::enterprise::entities::PasswordRecovery;
use crate::enterprise::value_objects::Email;

pub struct SendRecoveryLinkRequest {
    pub email: Email,
}

pub struct SendRecoveryLinkUseCase {
    pub user_repository: Arc<dyn UserRepository>,
    pub password_repository: Arc<dyn PasswordRepository>,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub secrets: Arc<dyn Secrets>,
    pub web_url: String,
    pub support_email: Option<Email>,
}

impl SendRecoveryLinkUseCase {
    pub async fn handle(&self, request: SendRecoveryLinkRequest) -> Result<(), UseCaseError> {
        let Some(user) = self
            .user_repository
            .find_by_verified_email(&request.email)
            .await?
        else {
            return Ok(());
        };
        let secret = self.secrets.generate_token()?;
        let token = format!("{}.{secret}", user.id().simple());
        let token_hash = self.secrets.hash(RECOVERY_TOKEN, &token);
        self.password_repository
            .save_recovery(&PasswordRecovery::new(&user, token_hash, clock::now()))
            .await?;
        let web_url = &self.web_url;
        self.email_gateway
            .send(&EmailMessage {
                id: Uuid::now_v7(),
                takes_replies: false,
                to: user.email().address().to_string(),
                subject: "Crie uma nova senha no Imobflix".into(),
                text: format!(
                    "Recebemos um pedido para criar uma nova senha no Imobflix.\n\n\
                     Para criar a senha, abra o link:\n{web_url}/redefinir-senha#token={token}\n\n\
                     Ele vale por {} minutos e funciona uma vez. Se chegou mais de um, use qualquer um deles: depois disso, os outros deixam de valer.\n\n\
                     Se não foi você, ignore este e-mail. Sua senha continua a mesma. \
                     O Imobflix nunca pede sua senha ou código por e-mail.\n\n\
                     Não encaminhe este e-mail: quem abrir o link pode trocar a sua senha.\n{}",
                    PasswordRecovery::LIFETIME.whole_minutes(),
                    questions_to(self.support_email.as_ref())
                ),
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::InMemoryEmailGateway;
    use crate::application::repositories::fakes::{
        InMemoryPasswordRepository, InMemoryUserRepository,
    };
    use crate::test_support::{secrets, verified_user};

    #[tokio::test]
    async fn only_a_known_address_gets_a_link_and_only_the_hash_is_stored() {
        let email_gateway = Arc::new(InMemoryEmailGateway::default());
        let passwords = Arc::new(InMemoryPasswordRepository::default());
        let use_case = SendRecoveryLinkUseCase {
            user_repository: Arc::new(InMemoryUserRepository {
                users: vec![verified_user("Ana.Silva@gmail.com")],
            }),
            password_repository: passwords.clone(),
            email_gateway: email_gateway.clone(),
            secrets: secrets(),
            web_url: "https://imobflix.example".into(),
            support_email: Some(Email::parse("suporte@example.com").unwrap()),
        };

        for address in ["ninguem@gmail.com", "anasilva+x@gmail.com"] {
            let email = Email::parse(address).unwrap();
            use_case
                .handle(SendRecoveryLinkRequest { email })
                .await
                .unwrap();
        }

        let sent = email_gateway.sent();
        assert!(sent.iter().all(|one| !one.takes_replies));
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].to, "Ana.Silva@gmail.com");
        let (_, rest) = sent[0]
            .text
            .split_once("https://imobflix.example/redefinir-senha#token=")
            .unwrap();
        let token = rest.lines().next().unwrap();
        assert!(!sent[0].subject.contains(token));
        assert!(rest.ends_with("\n\nDúvidas? Escreva para suporte@example.com.\n"));
        let stored = passwords.stored();
        assert_eq!(stored.recoveries.len(), 1);
        let recovery = &stored.recoveries[0];
        assert_eq!(recovery.token_hash(), secrets().hash(RECOVERY_TOKEN, token));
        assert_ne!(recovery.token_hash(), token);
        assert_eq!(
            (recovery.expires_at() - recovery.created_at()).whole_minutes(),
            90
        );
    }
}
