use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};

use crate::application::gateways::{EmailGateway, EmailMessage};
use crate::application::repositories::traits::{ClaimedTermsEmail, TermsEmailRepository};
use crate::enterprise::entities::{TermsAnnouncement, TermsSchedule};

pub struct AnnounceTermsUseCase {
    pub schedule: TermsSchedule,
    pub terms_email_repository: Arc<dyn TermsEmailRepository>,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
}

impl AnnounceTermsUseCase {
    pub async fn handle(&self) -> Result<bool, UseCaseError> {
        let now = clock::now();
        for announcement in self.schedule.announced(clock::business_date(now)) {
            let claimed = self.terms_email_repository.claim(&announcement, now);
            if let Some(claimed) = claimed.await? {
                let id = claimed.id;
                let message = self.message(claimed, &announcement);
                self.email_gateway.send(&message).await?;
                self.terms_email_repository.mark_sent(id, now).await?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn message(
        &self,
        claimed: ClaimedTermsEmail,
        announcement: &TermsAnnouncement,
    ) -> EmailMessage {
        let day = announcement.effective_on;
        let day = format!(
            "{:02}/{:02}/{}",
            day.day(),
            u8::from(day.month()),
            day.year()
        );
        EmailMessage {
            id: claimed.email_id,
            takes_replies: true,
            to: claimed.to,
            subject: format!("Novos Termos a partir de {day}"),
            text: format!(
                "Os Termos de uso e a Política de privacidade do Imobflix têm uma versão nova, \
                 que vale a partir de {day}.\n\n\
                 Leia os textos:\n{url}/termos/{version}\n{url}/privacidade/{version}\n\n\
                 Para aceitar, entre no Imobflix. A partir de {day}, você só volta a usar sua \
                 conta depois de aceitar. Não aceitar não apaga nada.\n\n\
                 O Imobflix nunca pede sua senha ou código por e-mail.\n",
                url = self.web_url,
                version = announcement.version
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::InMemoryEmailGateway;
    use crate::application::repositories::fakes::InMemoryTermsEmailRepository;

    #[tokio::test]
    async fn an_announced_version_is_told_with_its_date_one_person_at_a_time() {
        let emails = Arc::new(InMemoryEmailGateway::default());
        let repository = Arc::new(InMemoryTermsEmailRepository::default());
        let announce = |versions: &str| AnnounceTermsUseCase {
            schedule: TermsSchedule::parse(versions).unwrap(),
            terms_email_repository: repository.clone(),
            email_gateway: emails.clone(),
            web_url: "https://imobflix.example".into(),
        };
        let claimed = ClaimedTermsEmail {
            id: Uuid::now_v7(),
            email_id: Uuid::now_v7(),
            to: "ana@example.com".into(),
        };
        let due = || repository.due.lock().unwrap().push(claimed.clone());

        due();
        for silent in ["", "1.0@2026-01-01", "1.0@2999-01-15:notice"] {
            assert!(!announce(silent).handle().await.unwrap(), "{silent}");
        }
        assert!(emails.sent().is_empty());

        let announced = announce("1.0@2999-01-15");
        emails.refuse(true);
        assert!(announced.handle().await.is_err());
        assert!(repository.sent.lock().unwrap().is_empty());

        emails.refuse(false);
        due();
        assert!(announced.handle().await.unwrap());
        assert!(!announced.handle().await.unwrap());
        let sent = emails.sent();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].takes_replies);
        assert_eq!(
            (sent[0].id, sent[0].to.as_str()),
            (claimed.email_id, "ana@example.com")
        );
        assert_eq!(sent[0].subject, "Novos Termos a partir de 15/01/2999");
        for text in ["termos", "privacidade"] {
            let link = format!("https://imobflix.example/{text}/1.0\n");
            assert!(sent[0].text.contains(&link), "{link}");
        }
        assert_eq!(*repository.sent.lock().unwrap(), [claimed.id]);
    }
}
