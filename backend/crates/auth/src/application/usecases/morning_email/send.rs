use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use time::{Date, OffsetDateTime, Time};

use crate::application::gateways::{EMAIL_QUOTA_OVER, EmailGateway, EmailMessage};
use crate::application::ports::{AccountDay, DayAgenda};
use crate::application::repositories::traits::{ClaimedMorningEmail, MorningEmailRepository};
use crate::application::usecases::terms::TermsCheck;

const FIRST_HOUR: u8 = 7;
const GIVES_UP_AT: u8 = 12;

pub struct SendMorningEmailUseCase {
    pub morning_email_repository: Arc<dyn MorningEmailRepository>,
    pub agenda: Arc<dyn DayAgenda>,
    pub terms_check: TermsCheck,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
}

impl SendMorningEmailUseCase {
    /// One person at a time. False when nobody waits.
    pub async fn handle(&self, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        if !(FIRST_HOUR..GIVES_UP_AT).contains(&clock::business_time(now).hour()) {
            return Ok(false);
        }
        let Some(claimed) = self.morning_email_repository.claim(now).await? else {
            return Ok(false);
        };
        match self.tell(&claimed, now).await {
            Ok(()) => self.morning_email_repository.finish(&claimed, now).await?,
            Err(UseCaseError::ExternalService(detail)) if detail == EMAIL_QUOTA_OVER => {
                let id = claimed.email_id;
                tracing::warn!(%id, "the quota of the mail service is over, a morning e-mail was given up");
                self.morning_email_repository.finish(&claimed, now).await?;
            }
            Err(error) => {
                let id = claimed.email_id;
                tracing::warn!(%id, %error, "a morning e-mail was not sent, will retry");
            }
        }
        Ok(true)
    }

    async fn tell(
        &self,
        claimed: &ClaimedMorningEmail,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        if self.terms_check.is_outdated(claimed.user_id).await? {
            return Ok(());
        }
        let mut accounts = self.agenda.of(claimed.user_id, now).await?;
        accounts.retain(|account| !account.visits.is_empty() || !account.follow_ups.is_empty());
        if accounts.is_empty() {
            return Ok(());
        }
        let message = EmailMessage {
            id: claimed.email_id,
            takes_replies: true,
            to: claimed.to.clone(),
            subject: "Sua agenda de hoje no Imobflix".into(),
            text: text(&accounts, clock::business_date(now), &self.web_url),
        };
        self.email_gateway.send(&message).await
    }
}

fn text(accounts: &[AccountDay], day: Date, web_url: &str) -> String {
    let accounts: Vec<String> = accounts
        .iter()
        .map(|account| {
            format!(
                "{}\n{}{}Abrir a agenda: {web_url}/agenda?conta={}\n",
                account.name,
                line(&account.visits, "visita", "visitas"),
                line(&account.follow_ups, "follow-up", "follow-ups"),
                account.workspace_id,
            )
        })
        .collect();
    format!(
        "Hoje, {:02}/{:02}/{}, você tem na agenda:\n\n{}\n\
         Você recebe este e-mail porque ligou o \"E-mail da manhã\". \
         Para desligar, entre em Configurações, Segurança:\n{web_url}/configuracoes/seguranca\n\n\
         O Imobflix nunca pede sua senha ou código por e-mail.\n",
        day.day(),
        u8::from(day.month()),
        day.year(),
        accounts.join("\n"),
    )
}

fn line(hours: &[Option<Time>], one: &str, many: &str) -> String {
    if hours.is_empty() {
        return String::new();
    }
    let noun = if hours.len() == 1 { one } else { many };
    let mut parts: Vec<String> = hours
        .iter()
        .flatten()
        .map(|hour| format!("{:02}:{:02}", hour.hour(), hour.minute()))
        .collect();
    let without_hour = hours.len() - parts.len();
    if parts.is_empty() {
        return format!("- {without_hour} {noun} sem hora\n");
    }
    if without_hour > 0 {
        parts.push(format!("{without_hour} sem hora"));
    }
    let last = parts.pop().unwrap_or_default();
    let listed = match parts.is_empty() {
        true => last,
        false => format!("{} e {last}", parts.join(", ")),
    };
    format!("- {} {noun}: {listed}\n", hours.len())
}

#[cfg(test)]
mod tests {
    use time::macros::{date, time};
    use uuid::Uuid;

    use super::*;

    #[test]
    fn it_says_how_many_and_when_of_each_account() {
        let account = |name: &str, visits, follow_ups| AccountDay {
            workspace_id: Uuid::nil(),
            name: name.into(),
            visits,
            follow_ups,
        };
        let accounts = [
            account(
                "Conta Exemplo",
                vec![Some(time!(10:00)), Some(time!(15:30))],
                vec![Some(time!(09:05)), None, None],
            ),
            account("Outra Conta", Vec::new(), vec![None]),
        ];

        let link = "Abrir a agenda: https://imobflix.example/agenda?conta=00000000-0000-0000-0000-000000000000";
        assert_eq!(
            text(&accounts, date!(2026 - 01 - 05), "https://imobflix.example"),
            format!(
                "Hoje, 05/01/2026, você tem na agenda:\n\n\
                 Conta Exemplo\n\
                 - 2 visitas: 10:00 e 15:30\n\
                 - 3 follow-ups: 09:05 e 2 sem hora\n\
                 {link}\n\n\
                 Outra Conta\n\
                 - 1 follow-up sem hora\n\
                 {link}\n\n\
                 Você recebe este e-mail porque ligou o \"E-mail da manhã\". \
                 Para desligar, entre em Configurações, Segurança:\n\
                 https://imobflix.example/configuracoes/seguranca\n\n\
                 O Imobflix nunca pede sua senha ou código por e-mail.\n"
            )
        );
        let three = [Some(time!(08:00)), Some(time!(09:00)), Some(time!(10:00))];
        assert_eq!(
            line(&three, "visita", "visitas"),
            "- 3 visitas: 08:00, 09:00 e 10:00\n"
        );
        assert_eq!(
            line(&three[..1], "visita", "visitas"),
            "- 1 visita: 08:00\n"
        );
    }
}
