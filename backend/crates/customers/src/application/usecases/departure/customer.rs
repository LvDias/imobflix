use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::who_leaves;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::DepartureRepository;
use crate::enterprise::entities::{BlockFate, DataBlock, StayReason};
use crate::enterprise::value_objects::DocumentKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepartureItem {
    Block(DataBlock),
    File {
        id: Uuid,
        name: String,
        kind: DocumentKind,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoingItem {
    pub item: DepartureItem,
    /// The day the agency changed it, if it did.
    pub changed_on: Option<Date>,
    pub is_my_value: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GetDepartureCustomerResponse {
    pub goes: Vec<GoingItem>,
    pub stays: Vec<(DepartureItem, StayReason)>,
    pub has_mixed_deal: bool,
    pub agency_copy_days: Option<i64>,
    pub has_referrals: bool,
}

pub struct GetDepartureCustomerUseCase {
    departure_repository: Arc<dyn DepartureRepository>,
    members: Arc<dyn MemberDirectory>,
    agency_copy_days: Option<i64>,
    has_referrals: bool,
}

impl GetDepartureCustomerUseCase {
    pub fn new(
        departure_repository: Arc<dyn DepartureRepository>,
        members: Arc<dyn MemberDirectory>,
        agency_copy_days: Option<i64>,
        has_referrals: bool,
    ) -> Self {
        Self {
            departure_repository,
            members,
            agency_copy_days,
            has_referrals,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        contact_id: Uuid,
    ) -> Result<GetDepartureCustomerResponse, UseCaseError> {
        let member = who_leaves(self.members.as_ref(), actor, None).await?;
        let detail = self
            .departure_repository
            .contact(actor.into(), (&member).into(), contact_id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let today = clock::business_date(clock::now());
        let mut response = GetDepartureCustomerResponse {
            has_mixed_deal: detail.has_mixed_deal,
            agency_copy_days: self.agency_copy_days,
            has_referrals: self.has_referrals,
            ..Default::default()
        };
        for block in detail.blocks {
            let item = DepartureItem::Block(block.block);
            let (changed_on, is_my_value) = match block.fate(today) {
                BlockFate::Stays(reason) => {
                    response.stays.push((item, reason));
                    continue;
                }
                BlockFate::Goes { changed_on } => {
                    (changed_on, block.has_fact && changed_on.is_none())
                }
                BlockFate::GoesAsTheBrokerRecorded { changed_on } => (Some(changed_on), true),
            };
            response.goes.push(GoingItem {
                item,
                changed_on,
                is_my_value,
            });
        }
        for file in detail.files {
            let item = DepartureItem::File {
                id: file.id,
                name: file.name,
                kind: file.at_departure.kind,
            };
            match file.at_departure.stays() {
                Some(reason) => response.stays.push((item, reason)),
                None => response.goes.push(GoingItem {
                    item,
                    changed_on: None,
                    is_my_value: true,
                }),
            }
        }
        Ok(response)
    }
}
