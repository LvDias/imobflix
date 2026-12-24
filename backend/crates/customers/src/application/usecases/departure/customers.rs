use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::{Plan, who_leaves};
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{DepartureContact, DepartureRepository};
use crate::enterprise::entities::DealFate;

const SHOWN_CLOSED_DEALS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepartureGroup {
    Goes,
    Stays,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartureCustomer {
    pub id: Uuid,
    pub name: String,
    /// The deals the reader opens that have the same end as the customer.
    pub deals: usize,
    pub closed_deals: Vec<(Option<String>, Date)>,
    pub closed_deals_total: usize,
}

pub struct ListDepartureCustomersResponse {
    pub data: Vec<DepartureCustomer>,
    pub meta: PageMeta,
}

pub struct ListDepartureCustomersUseCase {
    departure_repository: Arc<dyn DepartureRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl ListDepartureCustomersUseCase {
    pub fn new(
        departure_repository: Arc<dyn DepartureRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            departure_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        group: DepartureGroup,
        text: Option<&str>,
        page: PageRequest,
    ) -> Result<ListDepartureCustomersResponse, UseCaseError> {
        let member = who_leaves(self.members.as_ref(), actor, None).await?;
        let text = text.map(str::trim).filter(|text| !text.is_empty());
        let snapshot = self
            .departure_repository
            .snapshot(actor.into(), (&member).into(), text)
            .await?;
        let plan = Plan::new(snapshot, clock::business_date(clock::now()));
        let found: Vec<_> = match group {
            DepartureGroup::Goes => plan.going().filter(|contact| contact.is_found).collect(),
            DepartureGroup::Stays => plan.staying().filter(|contact| contact.is_found).collect(),
        };
        let data = found
            .iter()
            .skip(usize::try_from(page.offset()).unwrap_or(usize::MAX))
            .take(usize::try_from(page.limit()).unwrap_or_default())
            .map(|contact| customer(&plan, group, contact))
            .collect();
        Ok(ListDepartureCustomersResponse {
            data,
            meta: page.meta(found.len() as u64),
        })
    }
}

fn customer(plan: &Plan, group: DepartureGroup, contact: &DepartureContact) -> DepartureCustomer {
    let of_this = |main: Option<Uuid>, parties: &[Uuid]| {
        main == Some(contact.id) || parties.contains(&contact.id)
    };
    let fate_of_the_group = match group {
        DepartureGroup::Goes => DealFate::Goes,
        DepartureGroup::Stays => DealFate::StaysOfTheAgency,
    };
    let closed = plan
        .deals
        .iter()
        .filter(|(deal, fate)| {
            *fate == DealFate::StaysClosed
                && deal.is_seen
                && of_this(deal.main_contact_id, &deal.contact_ids)
        })
        .filter_map(|(deal, _)| Some((deal.property_title.clone(), deal.closed_on?)));
    DepartureCustomer {
        id: contact.id,
        name: contact.name.clone(),
        deals: plan
            .deals
            .iter()
            .filter(|(deal, fate)| {
                deal.is_seen
                    && *fate == fate_of_the_group
                    && deal.main_contact_id == Some(contact.id)
            })
            .count(),
        closed_deals_total: closed.clone().count(),
        closed_deals: closed.take(SHOWN_CLOSED_DEALS).collect(),
    }
}
