use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use crate::application::gateways::{EmailGateway, EmailMessage};
use crate::application::repositories::traits::NoticeRepository;
use crate::enterprise::entities::{Notice, NoticeKind};
use crate::enterprise::value_objects::Email;

pub struct SendDueNoticesUseCase {
    pub notice_repository: Arc<dyn NoticeRepository>,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
    pub support_email: Option<Email>,
}

impl SendDueNoticesUseCase {
    pub async fn handle(&self) -> Result<(), UseCaseError> {
        while let Some(claimed) = self.notice_repository.claim_due(clock::now()).await? {
            let notice = claimed.notice;
            match self.email_gateway.send(&self.message(&notice)).await {
                Ok(()) => self.notice_repository.delete(notice.id).await?,
                Err(error) if claimed.attempts >= Notice::MAX_ATTEMPTS => {
                    tracing::error!(id = %notice.id, kind = notice.kind.as_str(), %error, "notice gave up after max attempts");
                    self.notice_repository.delete(notice.id).await?;
                }
                Err(error) => {
                    tracing::warn!(id = %notice.id, kind = notice.kind.as_str(), %error, "notice was not sent, will retry");
                }
            }
        }
        Ok(())
    }

    fn message(&self, notice: &Notice) -> EmailMessage {
        let new_password = format!(
            "crie uma nova senha agora:\n{}/recuperar-senha",
            self.web_url
        );
        let support = match &self.support_email {
            Some(email) => format!("fale com o suporte do Imobflix: {}", email.address()),
            None => "fale com o suporte do Imobflix.".to_string(),
        };
        let (subject, event, advice) = match notice.kind {
            NoticeKind::PasswordChanged => (
                "Sua senha foi alterada",
                "A senha do seu acesso ao Imobflix foi alterada",
                format!("Se não foi você, {new_password}"),
            ),
            NoticeKind::EmailChanged => (
                "Seu e-mail foi alterado",
                "O e-mail do seu acesso ao Imobflix foi alterado",
                format!("Este endereço não entra mais na sua conta. Se não foi você, {support}"),
            ),
            NoticeKind::PhoneChanged => (
                "Seu celular foi alterado",
                "O celular do seu acesso ao Imobflix foi alterado",
                format!("Se não foi você, {new_password}\n\nDepois, {support}"),
            ),
            NoticeKind::TwoFactorEnabled => (
                "Verificação em duas etapas ativada",
                "A verificação em duas etapas do seu acesso ao Imobflix foi ativada",
                format!("Se não foi você, {new_password}\n\nDepois, {support}"),
            ),
            NoticeKind::TwoFactorDisabled => (
                "Verificação em duas etapas desativada",
                "A verificação em duas etapas do seu acesso ao Imobflix foi desativada",
                format!("Se não foi você, {new_password}\n\nDepois, {support}"),
            ),
            NoticeKind::SecondStepBlocked => (
                "Muitas tentativas na verificação em duas etapas",
                "A verificação em duas etapas do seu acesso ao Imobflix foi bloqueada por alguns minutos, depois de várias tentativas erradas,",
                format!("Se não foi você, alguém pode saber a sua senha: {new_password}"),
            ),
        };
        let at = clock::business_time(notice.occurred_at);
        EmailMessage {
            id: notice.id,
            to: notice.recipient.clone(),
            subject: subject.into(),
            text: format!(
                "{event} em {:02}/{:02}/{} às {:02}:{:02} (horário de Brasília).\n\n\
                 Se foi você, não precisa fazer nada.\n\n\
                 {advice}\n\n\
                 O Imobflix nunca pede sua senha ou código por e-mail.\n",
                at.day(),
                u8::from(at.month()),
                at.year(),
                at.hour(),
                at.minute(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::application::gateways::InMemoryEmailGateway;
    use crate::application::repositories::fakes::InMemoryNoticeRepository;
    use crate::test_support::verified_user;

    struct Scenario {
        notices: Arc<InMemoryNoticeRepository>,
        emails: Arc<InMemoryEmailGateway>,
        use_case: SendDueNoticesUseCase,
    }

    fn scenario() -> Scenario {
        let notices = Arc::new(InMemoryNoticeRepository::default());
        let emails = Arc::new(InMemoryEmailGateway::default());
        Scenario {
            use_case: SendDueNoticesUseCase {
                notice_repository: notices.clone(),
                email_gateway: emails.clone(),
                web_url: "https://imobflix.example".into(),
                support_email: Some(Email::parse("suporte@example.com").unwrap()),
            },
            notices,
            emails,
        }
    }

    #[tokio::test]
    async fn each_kind_says_what_happened_when_and_what_to_do() {
        let Scenario {
            notices,
            emails,
            use_case,
        } = scenario();
        let user = verified_user("Ana.Silva@gmail.com");
        for kind in NoticeKind::ALL {
            let notice = Notice::new(&user, kind, datetime!(2026-01-01 02:05 UTC));
            notices.save(&notice).await.unwrap();
        }

        use_case.handle().await.unwrap();

        assert!(notices.pending().is_empty());
        let sent = emails.sent();
        for (message, (subject, advice)) in sent.iter().zip([
            ("Sua senha foi alterada", "/recuperar-senha\n"),
            ("Seu e-mail foi alterado", "suporte@example.com"),
            ("Seu celular foi alterado", "suporte@example.com"),
            ("Verificação em duas etapas ativada", "/recuperar-senha\n"),
            (
                "Verificação em duas etapas desativada",
                "/recuperar-senha\n",
            ),
            (
                "Muitas tentativas na verificação em duas etapas",
                "https://imobflix.example/recuperar-senha\n",
            ),
        ]) {
            assert_eq!(message.subject, subject);
            assert_eq!(message.to, "Ana.Silva@gmail.com");
            assert!(message.text.contains("31/12/2025 às 23:05"));
            assert!(message.text.contains(advice), "{}", message.text);
        }
        assert_eq!(sent.len(), NoticeKind::ALL.len());
    }

    #[tokio::test]
    async fn a_refused_notice_is_sent_later_with_the_same_id() {
        let Scenario {
            notices,
            emails,
            use_case,
        } = scenario();
        let user = verified_user("ana@example.com");
        let notice = Notice::new(&user, NoticeKind::PasswordChanged, clock::now());
        notices.save(&notice).await.unwrap();
        emails.refuse(true);
        use_case.handle().await.unwrap();
        assert_eq!(notices.pending().len(), 1);

        emails.refuse(false);
        use_case.handle().await.unwrap();
        assert!(emails.sent().is_empty());
        notices.make_due();
        use_case.handle().await.unwrap();

        assert_eq!(emails.sent()[0].id, notice.id);
        assert!(notices.pending().is_empty());
    }

    #[tokio::test]
    async fn after_the_last_attempt_the_notice_and_its_address_are_deleted() {
        let Scenario {
            notices,
            emails,
            use_case,
        } = scenario();
        let user = verified_user("ana@example.com");
        let notice = Notice::new(&user, NoticeKind::PasswordChanged, clock::now());
        notices.save(&notice).await.unwrap();
        emails.refuse(true);

        for attempt in 1..=Notice::MAX_ATTEMPTS {
            assert_eq!(notices.pending().len(), 1, "{attempt}");
            notices.make_due();
            use_case.handle().await.unwrap();
        }

        assert!(notices.pending().is_empty());
    }
}
