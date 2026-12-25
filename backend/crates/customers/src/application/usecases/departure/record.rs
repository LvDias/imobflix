use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::ports::{Member, MemberDirectory};
use crate::application::repositories::traits::{
    ArrivalProgress, CommissionAnswer, ContestAnswer, DepartedProperty, DepartureRecordRepository,
    DepartureSide, DepartureSummary, SettledDeal, SettlementKey,
};
use crate::application::scope::READ_ALL_PERMISSION;
use crate::enterprise::value_objects::{Fee, text};

const MAX_REASON: usize = 500;
/// The routines run every hour, so what waits this long failed more than once.
const LATE_AFTER: Duration = Duration::days(1);

/// `name`: the agency, for the person, and the person, for the agency.
pub struct DepartureView {
    pub summary: DepartureSummary,
    pub name: Option<String>,
    pub ended_by: Option<String>,
    /// Only for the person.
    pub arrival: Option<ArrivalView>,
    pub is_delivery_paused: bool,
}

pub struct ArrivalView {
    pub progress: ArrivalProgress,
    /// There is an account, and something that could already be there is not.
    pub is_late: bool,
    /// The nearest last day of the documents, and how many customers have it.
    pub documents_until: Option<(Date, usize)>,
}

impl ArrivalView {
    fn new(
        progress: ArrivalProgress,
        account_since: Option<OffsetDateTime>,
        now: OffsetDateTime,
    ) -> Self {
        let is_old = |since: Option<OffsetDateTime>| since.is_some_and(|at| at < now - LATE_AFTER);
        let today = clock::business_date(now);
        let days = progress.terms.iter().map(|term| term.last_day(today));
        let nearest = days.clone().min();
        Self {
            is_late: is_old(account_since) && is_old(progress.waiting_since),
            documents_until: nearest
                .map(|nearest| (nearest, days.filter(|day| *day == nearest).count())),
            progress,
        }
    }
}

pub struct ListDeparturesResponse {
    pub data: Vec<DepartureView>,
    pub meta: PageMeta,
}

pub struct GetDepartureResponse {
    pub departure: DepartureView,
    pub deals: Vec<SettledDeal>,
    pub properties: Vec<DepartedProperty>,
}

fn authorize(actor: &Actor, permission: &str) -> Result<DepartureSide, UseCaseError> {
    actor.require(permission)?;
    actor.require(READ_ALL_PERMISSION)?;
    actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
    Ok(DepartureSide::Agency(actor.workspace_id()))
}

fn above_zero(value: Fee) -> Result<Fee, UseCaseError> {
    let is_zero = match value {
        Fee::Amount(cents) => cents <= 0,
        Fee::Percentage(percentage) => percentage.decimal().is_zero(),
    };
    if is_zero {
        return Err(UseCaseError::validation(
            "commission",
            "Informe uma comissão maior que zero.",
        ));
    }
    Ok(value)
}

/// What the person who left and the agency still read of the departure, and answer to each other. The
/// system records: it never moves money, and no answer changes the term.
pub struct DepartureRecordUseCase {
    pub records: Arc<dyn DepartureRecordRepository>,
    pub members: Arc<dyn MemberDirectory>,
    /// Whether the documents have a term to wait.
    pub waits: bool,
    pub is_delivery_paused: bool,
}

impl DepartureRecordUseCase {
    pub async fn list_mine(
        &self,
        user_id: Uuid,
        page: PageRequest,
    ) -> Result<ListDeparturesResponse, UseCaseError> {
        self.list(DepartureSide::Person(user_id), page).await
    }

    pub async fn list_of_agency(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<ListDeparturesResponse, UseCaseError> {
        self.list(authorize(actor, "customer:read")?, page).await
    }

    pub async fn get_mine(
        &self,
        user_id: Uuid,
        id: Uuid,
    ) -> Result<GetDepartureResponse, UseCaseError> {
        self.get(DepartureSide::Person(user_id), id).await
    }

    pub async fn get_of_agency(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<GetDepartureResponse, UseCaseError> {
        self.get(authorize(actor, "customer:read")?, id).await
    }

    pub async fn record_commission(
        &self,
        actor: &Actor,
        key: SettlementKey,
        value: Fee,
        replaces: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        authorize(actor, "customer:write")?;
        let value = above_zero(value)?;
        self.records
            .record_commission(actor, key, value, replaces)
            .await
    }

    pub async fn answer_commission(
        &self,
        user_id: Uuid,
        key: SettlementKey,
        commission_id: Uuid,
        answer: CommissionAnswer,
    ) -> Result<(), UseCaseError> {
        self.records
            .answer_commission(user_id, key, commission_id, answer, clock::now())
            .await
    }

    pub async fn contest(
        &self,
        user_id: Uuid,
        key: SettlementKey,
        reason: String,
        asked: Option<Fee>,
    ) -> Result<(), UseCaseError> {
        let reason = text::paragraph("reason", Some(reason), MAX_REASON)?
            .ok_or_else(|| UseCaseError::validation("reason", "Escreva o motivo."))?;
        let asked = asked.map(above_zero).transpose()?;
        self.records
            .contest(user_id, key, reason, asked, clock::now())
            .await
    }

    pub async fn answer_contest(
        &self,
        actor: &Actor,
        key: SettlementKey,
        answer: ContestAnswer,
    ) -> Result<(), UseCaseError> {
        authorize(actor, "customer:write")?;
        self.records
            .answer_contest(actor, key, answer, clock::now())
            .await
    }

    async fn list(
        &self,
        side: DepartureSide,
        page: PageRequest,
    ) -> Result<ListDeparturesResponse, UseCaseError> {
        let (summaries, total) = self.records.list(side, page).await?;
        Ok(ListDeparturesResponse {
            data: self.named(side, summaries).await?,
            meta: page.meta(total),
        })
    }

    async fn get(
        &self,
        side: DepartureSide,
        id: Uuid,
    ) -> Result<GetDepartureResponse, UseCaseError> {
        let not_found = UseCaseError::NotFound("departure");
        let (summary, deals, properties) = self.records.find(side, id).await?.ok_or(not_found)?;
        let departure = self.named(side, vec![summary]).await?.pop();
        Ok(GetDepartureResponse {
            departure: departure.ok_or(UseCaseError::NotFound("departure"))?,
            deals,
            properties,
        })
    }

    async fn named(
        &self,
        side: DepartureSide,
        summaries: Vec<DepartureSummary>,
    ) -> Result<Vec<DepartureView>, UseCaseError> {
        let (agencies, members): (HashMap<Uuid, String>, Vec<Member>) = match side {
            DepartureSide::Person(_) => {
                let left: Vec<(Uuid, Uuid)> = summaries
                    .iter()
                    .map(|one| (one.workspace_id, one.member_id))
                    .collect();
                (self.members.accepted_names(&left).await?, Vec::new())
            }
            DepartureSide::Agency(workspace_id) => {
                (HashMap::new(), self.members.list(workspace_id).await?)
            }
        };
        let mut arrivals = self.arrivals(side, &summaries).await?;
        let name_of = |is_them: &dyn Fn(&Member) -> bool| {
            let member = members.iter().find(|member| is_them(member));
            member.map(|member| member.name.clone())
        };
        Ok(summaries
            .into_iter()
            .map(|summary| DepartureView {
                name: match side {
                    DepartureSide::Person(_) => agencies.get(&summary.member_id).cloned(),
                    DepartureSide::Agency(_) => name_of(&|one| one.user_id == summary.user_id),
                },
                ended_by: summary
                    .ended_by_member_id
                    .and_then(|id| name_of(&|one| one.id == id)),
                arrival: arrivals.remove(&summary.id),
                is_delivery_paused: self.is_delivery_paused,
                summary,
            })
            .collect())
    }

    async fn arrivals(
        &self,
        side: DepartureSide,
        summaries: &[DepartureSummary],
    ) -> Result<HashMap<Uuid, ArrivalView>, UseCaseError> {
        let DepartureSide::Person(user_id) = side else {
            return Ok(HashMap::new());
        };
        if summaries.is_empty() {
            return Ok(HashMap::new());
        }
        let since = self.members.individual_account_since(user_id).await?;
        let departures: Vec<_> = summaries
            .iter()
            .map(|one| (one.workspace_id, one.id))
            .collect();
        // The term does not run for who has an account.
        let has_term = self.waits && since.is_none();
        let mut progress = self.records.progress(&departures, has_term).await?;
        let now = clock::now();
        let view = |(_, id): &(Uuid, Uuid)| {
            let progress = progress.remove(id).unwrap_or_default();
            (*id, ArrivalView::new(progress, since, now))
        };
        Ok(departures.iter().map(view).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::WaitingTerm;
    use crate::enterprise::value_objects::FeePercentage;

    #[test]
    fn an_arrival_is_late_only_a_day_after_there_was_where_to_arrive() {
        let now = clock::now();
        let ago = |hours| Some(now - Duration::hours(hours));
        for (waiting_since, account_since, is_late) in [
            (ago(25), ago(25), true),
            (ago(25), ago(23), false),
            (ago(23), ago(25), false),
            (ago(25), None, false),
            (None, ago(25), false),
        ] {
            let progress = ArrivalProgress {
                waiting_since,
                ..ArrivalProgress::default()
            };
            let view = ArrivalView::new(progress, account_since, now);
            assert_eq!(view.is_late, is_late, "{waiting_since:?} {account_since:?}");
            assert_eq!(view.documents_until, None);
        }
    }

    #[test]
    fn the_nearest_day_is_said_with_how_many_have_it() {
        let now = clock::now();
        let today = clock::business_date(now);
        let left = |days| WaitingTerm {
            left_on: today - Duration::days(days),
            told_days: None,
            refused_since: None,
            warned_on: None,
            refused_days: 0,
            days_without_provider: 0,
        };
        let progress = ArrivalProgress {
            terms: vec![left(10), left(40), left(40)],
            ..ArrivalProgress::default()
        };
        let view = ArrivalView::new(progress, None, now);
        assert_eq!(view.documents_until, Some((today + Duration::days(50), 2)));
    }

    #[test]
    fn a_commission_is_above_zero() {
        let percentage = |value: &str| Fee::Percentage(FeePercentage::parse(value).unwrap());
        for refused in [Fee::Amount(0), Fee::Amount(-1), percentage("0.0000")] {
            let error = above_zero(refused).err().unwrap();
            assert_eq!(error.body().error.field.as_deref(), Some("commission"));
        }
        for accepted in [Fee::Amount(1), percentage("0.0001"), percentage("100")] {
            assert!(above_zero(accepted).is_ok());
        }
    }
}
