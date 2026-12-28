use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use crate::application::gateways::{EmailGateway, EmailMessage};
use crate::application::repositories::traits::{ClaimedNotice, NoticeRepository};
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
            let message = self.message(&claimed);
            let notice = claimed.notice;
            let departure_id = notice.departure.map(|departure| departure.departure_id);
            match self.email_gateway.send(&message).await {
                Ok(()) => self.notice_repository.delete(notice.id).await?,
                Err(error) if claimed.attempts >= Notice::MAX_ATTEMPTS => {
                    tracing::error!(id = %notice.id, user_id = %notice.user_id, ?departure_id, kind = notice.kind.as_str(), %error, "notice gave up after max attempts");
                    self.notice_repository.delete(notice.id).await?;
                }
                Err(error) => {
                    tracing::warn!(id = %notice.id, kind = notice.kind.as_str(), %error, "notice was not sent, will retry");
                }
            }
        }
        Ok(())
    }

    fn message(&self, claimed: &ClaimedNotice) -> EmailMessage {
        let notice = &claimed.notice;
        let when = format!(
            "{} (horário de Brasília)",
            clock::written_business_time(notice.occurred_at)
        );
        let recovery = format!("{}/recuperar-senha", self.web_url);
        let support = match &self.support_email {
            Some(email) => format!("com o suporte do Imobflix: {}", email.address()),
            None => "com o suporte do Imobflix.".to_string(),
        };
        let (agency, who_left, who_ended_it) = match &claimed.names {
            Some(names) => (
                names.agency.as_str(),
                names.who_left.as_str(),
                names.who_ended_it.as_str(),
            ),
            None => ("uma imobiliária", "Uma pessoa", "não encontramos o nome"),
        };
        let page = |list: &str| match notice.departure {
            Some(departure) => {
                format!(
                    "{}/configuracoes/{list}/{}",
                    self.web_url, departure.departure_id
                )
            }
            None => format!("{}/configuracoes/{list}", self.web_url),
        };
        let own_page = format!(
            "Veja o que foi com você, o que espera e o que ficou:\n{}",
            page("seguranca/saidas")
        );
        let agency_page = format!("Veja em Quem saiu:\n{}", page("membros/saidas"));
        let own_profile = format!("{}/configuracoes/perfil?etapa=creci", self.web_url);
        let nothing_to_do = "Se foi você, não precisa fazer nada.";
        let new_password = format!(
            "Se não foi você, crie uma nova senha agora:\n{recovery}\n\nDepois, fale {support}"
        );
        let only_support = format!(
            "Se não foi você, fale agora {support}\n\n\
             Este endereço não entra mais na sua conta, então criar uma nova senha não resolve."
        );
        let change_password = if claimed.signs_in {
            format!("Se não foi você, troque a senha agora: {recovery}\n\nDepois, fale {support}")
        } else {
            only_support.clone()
        };
        let (subject, event, own, advice) = match notice.kind {
            NoticeKind::PasswordChanged => (
                "Sua senha do Imobflix foi alterada",
                format!("A senha do seu acesso ao Imobflix foi alterada em {when}."),
                nothing_to_do,
                new_password,
            ),
            NoticeKind::EmailChanged => (
                "O e-mail do seu acesso ao Imobflix mudou",
                format!("O e-mail do seu acesso ao Imobflix foi alterado em {when}."),
                "Se foi você, não precisa fazer nada. A partir de agora, entre com o e-mail novo.",
                only_support,
            ),
            NoticeKind::PhoneChanged => (
                "O celular do seu acesso ao Imobflix mudou",
                format!("O celular do seu acesso ao Imobflix foi alterado em {when}."),
                nothing_to_do,
                new_password,
            ),
            NoticeKind::TwoFactorEnabled => (
                "Verificação em duas etapas ativada no Imobflix",
                format!(
                    "A verificação em duas etapas do seu acesso ao Imobflix foi ativada em {when}."
                ),
                nothing_to_do,
                new_password,
            ),
            NoticeKind::TwoFactorDisabled => (
                "Verificação em duas etapas desativada no Imobflix",
                format!(
                    "A verificação em duas etapas do seu acesso ao Imobflix foi desativada em {when}. \
                     Agora só a senha protege o seu acesso."
                ),
                nothing_to_do,
                new_password,
            ),
            NoticeKind::SecondStepBlocked => (
                "Alguém errou várias vezes o código do seu acesso ao Imobflix",
                format!(
                    "Em {when}, alguém errou várias vezes o código da verificação em duas etapas \
                     do seu acesso ao Imobflix. Bloqueamos novas tentativas por um tempo."
                ),
                "Se foi você, espere e tente de novo mais tarde.",
                format!(
                    "Se não foi você, alguém pode saber a sua senha. Crie uma nova agora:\n{recovery}"
                ),
            ),
            NoticeKind::DataDownloaded => (
                "Uma cópia dos seus dados foi baixada",
                format!("Uma cópia dos seus dados no Imobflix foi baixada em {when}."),
                nothing_to_do,
                change_password,
            ),
            NoticeKind::AccountExportRequested => (
                "Alguém pediu um arquivo com os seus clientes e negócios no Imobflix",
                format!(
                    "Um arquivo com os clientes e negócios da sua conta no Imobflix foi pedido em {when}. \
                     O arquivo só abre com a sua senha."
                ),
                nothing_to_do,
                change_password,
            ),
            NoticeKind::LeftAgency => (
                "Você saiu de uma imobiliária no Imobflix",
                format!("Você saiu de {agency} em {when}."),
                own_page.as_str(),
                format!(
                    "Se não foi você, crie uma nova senha agora:\n{recovery}\n\n\
                     Depois, fale com a imobiliária."
                ),
            ),
            NoticeKind::RemovedFromAgency => (
                "Sua participação em uma imobiliária terminou",
                format!("A sua participação em {agency} terminou em {when}."),
                own_page.as_str(),
                "Se você não esperava por isso, fale com a imobiliária.".into(),
            ),
            NoticeKind::MemberLeft => (
                "Uma pessoa saiu da sua imobiliária no Imobflix",
                format!("{who_left} saiu de {agency} em {when}.\nQuem confirmou: {who_ended_it}."),
                agency_page.as_str(),
                "Se você não esperava por isso, fale com quem confirmou.".into(),
            ),
            // The same for the three results, without what was decided.
            NoticeKind::CreciCheckEnded => (
                "A conferência do seu CRECI terminou",
                "Abra o Imobflix para ver o resultado.".into(),
                own_profile.as_str(),
                format!("Se tiver dúvidas, fale {support}"),
            ),
        };
        EmailMessage {
            id: notice.id,
            takes_replies: true,
            to: notice.recipient.clone(),
            subject: subject.into(),
            text: format!(
                "{event}\n\n{own}\n\n{advice}\n\n\
                 O Imobflix nunca pede sua senha ou código por e-mail.\n"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::InMemoryEmailGateway;
    use crate::application::repositories::fakes::InMemoryNoticeRepository;
    use crate::enterprise::entities::EndedMembership;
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
        let of_the_login = &NoticeKind::ALL[..7];
        for &kind in of_the_login {
            let notice = Notice::new(&user, kind, datetime!(2026-01-01 02:05 UTC));
            notices.save(&notice).await.unwrap();
        }

        use_case.handle().await.unwrap();

        assert!(notices.pending().is_empty());
        let sent = emails.sent();
        assert!(sent.iter().all(|one| one.takes_replies));
        for (message, (subject, advice)) in sent.iter().zip([
            ("Sua senha do Imobflix foi alterada", "suporte@example.com"),
            (
                "O e-mail do seu acesso ao Imobflix mudou",
                "Se não foi você, fale agora com o suporte do Imobflix: suporte@example.com\n",
            ),
            (
                "O celular do seu acesso ao Imobflix mudou",
                "suporte@example.com",
            ),
            (
                "Verificação em duas etapas ativada no Imobflix",
                "/recuperar-senha\n",
            ),
            (
                "Verificação em duas etapas desativada no Imobflix",
                "Agora só a senha protege o seu acesso.",
            ),
            (
                "Alguém errou várias vezes o código do seu acesso ao Imobflix",
                "https://imobflix.example/recuperar-senha\n",
            ),
            (
                "Uma cópia dos seus dados foi baixada",
                "Se não foi você, troque a senha agora: https://imobflix.example/recuperar-senha",
            ),
        ]) {
            assert_eq!(message.subject, subject);
            assert_eq!(message.to, "Ana.Silva@gmail.com");
            assert!(message.text.contains("31/12/2025 às 23:05"));
            assert!(message.text.contains(advice), "{}", message.text);
        }
        assert_eq!(sent.len(), of_the_login.len());
    }

    #[tokio::test]
    async fn a_departure_says_who_when_and_where_to_look() {
        let Scenario {
            notices,
            emails,
            use_case,
        } = scenario();
        let user = verified_user("ana@example.com");
        let departure_id = Uuid::now_v7();
        for &kind in &NoticeKind::ALL[7..10] {
            let mut notice = Notice::new(&user, kind, datetime!(2026-01-01 02:05 UTC));
            notice.departure = Some(EndedMembership {
                departure_id,
                member_id: Uuid::now_v7(),
                ended_by_member_id: Uuid::now_v7(),
            });
            notices.save(&notice).await.unwrap();
        }

        use_case.handle().await.unwrap();

        let sent = emails.sent();
        let [left, removed, managers] = &sent[..] else {
            panic!("three e-mails");
        };
        for message in [left, removed, managers] {
            assert!(message.text.contains("Imobiliária Inventada"));
            assert!(message.text.contains("em 31/12/2025 às 23:05"));
        }
        let own_page = format!("/configuracoes/seguranca/saidas/{departure_id}\n");
        assert!(left.text.contains(&own_page) && removed.text.contains(&own_page));
        assert!(left.text.contains("/recuperar-senha\n"));
        // Who ended it is told to the agency, not to who left.
        assert!(!removed.text.contains("Ana Inventada"));
        assert!(managers.text.contains("Bia Inventada saiu de"));
        assert!(managers.text.contains("Quem confirmou: Ana Inventada."));
        let agency_page = format!("/configuracoes/membros/saidas/{departure_id}\n");
        assert!(managers.text.contains(&agency_page));
    }

    #[tokio::test]
    async fn a_request_for_the_whole_account_says_what_locks_it_and_what_to_do() {
        let Scenario {
            notices,
            emails,
            use_case,
        } = scenario();
        let user = verified_user("ana@example.com");
        let at = datetime!(2026-01-01 02:05 UTC);
        let notice = Notice::new(&user, NoticeKind::AccountExportRequested, at);
        notices.save(&notice).await.unwrap();

        use_case.handle().await.unwrap();

        let sent = emails.sent();
        assert_eq!(
            sent[0].subject,
            "Alguém pediu um arquivo com os seus clientes e negócios no Imobflix"
        );
        for part in [
            "foi pedido em 31/12/2025 às 23:05",
            "O arquivo só abre com a sua senha.",
            "Se não foi você, troque a senha agora: https://imobflix.example/recuperar-senha",
        ] {
            assert!(sent[0].text.contains(part), "{}", sent[0].text);
        }
    }

    #[tokio::test]
    async fn the_end_of_a_creci_check_says_only_where_to_look() {
        let Scenario {
            notices,
            emails,
            use_case,
        } = scenario();
        let user = verified_user("ana@example.com");
        let notice = Notice::new(&user, NoticeKind::CreciCheckEnded, clock::now());
        notices.save(&notice).await.unwrap();

        use_case.handle().await.unwrap();

        let sent = emails.sent();
        assert_eq!(sent[0].subject, "A conferência do seu CRECI terminou");
        assert_eq!(
            sent[0].text,
            "Abra o Imobflix para ver o resultado.\n\n\
             https://imobflix.example/configuracoes/perfil?etapa=creci\n\n\
             Se tiver dúvidas, fale com o suporte do Imobflix: suporte@example.com\n\n\
             O Imobflix nunca pede sua senha ou código por e-mail.\n"
        );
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
