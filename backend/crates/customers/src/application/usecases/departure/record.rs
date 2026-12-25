use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use uuid::Uuid;

use crate::application::ports::{Member, MemberDirectory};
use crate::application::repositories::traits::{
    CommissionAnswer, ContestAnswer, DepartedProperty, DepartureRecordRepository, DepartureSide,
    DepartureSummary, SettledDeal, SettlementKey,
};
use crate::application::scope::READ_ALL_PERMISSION;
use crate::enterprise::value_objects::{Fee, text};

const MAX_REASON: usize = 500;

/// `name`: the agency, for the person, and the person, for the agency.
pub struct DepartureView {
    pub summary: DepartureSummary,
    pub name: Option<String>,
    pub ended_by: Option<String>,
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
                summary,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::FeePercentage;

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
