use shared_kernel::{UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::AskUseCase;
use crate::application::ports::{Model, Turn};
use crate::application::repositories::traits::SpendRepository;
use crate::context::AssistantConfig;
use crate::enterprise::entities::{ModelCall, Reached, Usage};

/// Who pays for every call of one question.
#[derive(Clone, Copy)]
pub struct Payer {
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    /// The id of the question: each one has one answer.
    pub answer_id: Uuid,
}

impl AskUseCase {
    pub(super) async fn reserve(
        &self,
        payer: Payer,
        turns: &[Turn],
        may_use_tools: bool,
    ) -> Result<ModelCall, UseCaseError> {
        let config = self.config.as_ref();
        let config = config.ok_or(UseCaseError::NotFound("assistant"))?;
        let (spend, model) = (self.spend_repository.as_ref(), self.model.as_ref());
        reserve(spend, config, model, payer, turns, may_use_tools).await
    }

    pub(super) async fn settle(&self, call: &ModelCall, charged: i64, usage: Option<Usage>) {
        settle(self.spend_repository.as_ref(), call, charged, usage).await;
    }
}

pub async fn reserve(
    spend_repository: &dyn SpendRepository,
    config: &AssistantConfig,
    model: &dyn Model,
    payer: Payer,
    turns: &[Turn],
    may_use_tools: bool,
) -> Result<ModelCall, UseCaseError> {
    let call = ModelCall {
        id: Uuid::now_v7(),
        workspace_id: payer.workspace_id,
        user_id: payer.user_id,
        answer_id: payer.answer_id,
        model: model.name(),
        reserved: model.most(turns, may_use_tools)?,
        started_at: clock::now(),
    };
    match spend_repository.reserve(&call, &config.ceilings).await? {
        None => Ok(call),
        Some(reached) => {
            tracing::warn!(?reached, "a limit of the chat was reached");
            Err(refused(reached, call.started_at))
        }
    }
}

/// A failure here leaves the reserve charged and never loses the answer.
pub async fn settle(
    spend_repository: &dyn SpendRepository,
    call: &ModelCall,
    charged: i64,
    usage: Option<Usage>,
) {
    if charged > call.reserved {
        tracing::error!(call_id = %call.id, "a call of the chat cost more than its reserve");
    }
    let settled = spend_repository
        .settle(call, charged, usage, clock::now())
        .await;
    if let Err(error) = settled {
        tracing::error!(call_id = %call.id, %error, "a call of the chat was not settled");
    }
}

/// The three ceilings of the month answer the same: the difference would tell the spend of
/// somebody else, or of this person in another account.
fn refused(reached: Reached, now: OffsetDateTime) -> UseCaseError {
    let (code, message, back) = match reached {
        Reached::Day => (
            "daily_limit_reached",
            "Você chegou ao limite de mensagens de hoje. Amanhã você pode continuar.".into(),
            clock::next_business_day_start(now),
        ),
        Reached::Everyone | Reached::Account | Reached::Person => {
            let today = clock::business_date(now);
            let days_left = today.month().length(today.year()) - today.day();
            let last_day = now + Duration::days(i64::from(days_left));
            let back = clock::next_business_day_start(last_day);
            let date = clock::business_date(back);
            let (day, month) = (date.day(), u8::from(date.month()));
            let message = format!(
                "O limite de uso da IA deste mês acabou. Ele volta em {day:02}/{month:02}/{}.",
                date.year()
            );
            ("monthly_limit_reached", message, back)
        }
    };
    UseCaseError::LimitReached {
        code,
        message,
        retry_after: Some(back - now),
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn the_ceilings_of_the_month_answer_the_same_and_say_when_they_come_back() {
        let told = |reached, now| match refused(reached, now) {
            UseCaseError::LimitReached {
                code,
                message,
                retry_after: Some(wait),
            } => (code, message, now + wait),
            other => panic!("{other:?}"),
        };
        for (now, date, back) in [
            (
                datetime!(2026-12-23 15:00 UTC),
                "01/01/2027",
                datetime!(2027-01-01 03:00 UTC),
            ),
            (
                datetime!(2027-02-01 02:59 UTC),
                "01/02/2027",
                datetime!(2027-02-01 03:00 UTC),
            ),
            (
                datetime!(2028-02-01 03:00 UTC),
                "01/03/2028",
                datetime!(2028-03-01 03:00 UTC),
            ),
        ] {
            let message = format!("O limite de uso da IA deste mês acabou. Ele volta em {date}.");
            for reached in [Reached::Everyone, Reached::Account, Reached::Person] {
                let expected = ("monthly_limit_reached", message.clone(), back);
                assert_eq!(told(reached, now), expected, "{reached:?}");
            }
        }
        let (code, _, back) = told(Reached::Day, datetime!(2026-12-24 02:59 UTC));
        assert_eq!(code, "daily_limit_reached");
        assert_eq!(back, datetime!(2026-12-24 03:00 UTC));
    }
}
