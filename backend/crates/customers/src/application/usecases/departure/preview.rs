use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::{Date, Duration};
use uuid::Uuid;

use super::{Plan, version_of, who_leaves};
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{
    DepartureDeal, DepartureProperty, DepartureRepository,
};
use crate::enterprise::entities::{
    ContestReason, DealFate, HoldFact, HoldReason, WaitingTerm, still_counts,
};
use crate::enterprise::value_objects::StageKind;

/// The page never grows with the account: the totals say the rest.
const SHOWN_DEALS: usize = 100;
const SHOWN_OTHER_DEALS: usize = 20;
const SHOWN_PROPERTIES: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amount {
    pub customers: usize,
    pub deals: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldEnd {
    Withdrawn,
    Lost,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldReason {
    pub reason: HoldReason,
    pub recorded_on: Date,
    pub ended: Option<(Date, HoldEnd)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DealShown {
    pub id: Uuid,
    /// By the reader. The title is None when it is not, and also when the deal has none.
    pub is_seen: bool,
    pub property_title: Option<String>,
    /// None when the reader does not see the main customer.
    pub contact: Option<(Uuid, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldDeal {
    pub deal: DealShown,
    pub is_customer_mine: bool,
    pub reasons: Vec<HeldReason>,
}

/// Its other deals leave the agency now too, and arrive with the customer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldCustomer {
    pub id: Uuid,
    pub name: String,
    pub other_deals: Vec<DealShown>,
    pub other_deals_total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestableDeal {
    pub deal: DealShown,
    pub reason: ContestReason,
    pub happened_on: Date,
}

/// The first ones, with the rented ones before: the page warns about each of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertiesShown {
    pub first: Vec<DepartureProperty>,
    pub total: usize,
}

impl<'a> FromIterator<&'a DepartureProperty> for PropertiesShown {
    fn from_iter<I: IntoIterator<Item = &'a DepartureProperty>>(properties: I) -> Self {
        let mut properties: Vec<_> = properties.into_iter().collect();
        properties.sort_by_key(|property| !property.has_rental_in_force);
        Self {
            total: properties.len(),
            first: properties
                .into_iter()
                .take(SHOWN_PROPERTIES)
                .cloned()
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertiesAtDeparture {
    pub goes: PropertiesShown,
    pub held: PropertiesShown,
    pub stays: PropertiesShown,
    /// Of the broker, and already removed: they do not go, and nobody restores them later.
    pub removed: usize,
    pub leaves_private_notes: bool,
}

/// Only for who looks at the departure of someone else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutTheMember {
    pub id: Uuid,
    pub name: String,
    pub reviews: i64,
    pub repeated_reviews: i64,
}

pub struct PreviewDepartureResponse {
    pub version: String,
    pub member: Option<AboutTheMember>,
    pub goes: Amount,
    pub held: Amount,
    pub stays: Amount,
    pub hold_days: Option<i64>,
    pub held_until: Option<Date>,
    pub documents_kept_until: Option<Date>,
    pub attended_by_colleagues: usize,
    pub removed_customers: usize,
    pub held_deals: Vec<HeldDeal>,
    pub held_customers: Vec<HeldCustomer>,
    pub held_customers_total: usize,
    pub contestable_deals: Vec<ContestableDeal>,
    pub contestable_total: usize,
    pub agency_copy_days: Option<i64>,
    pub is_delivery_paused: bool,
    pub has_referrals: bool,
    pub properties: PropertiesAtDeparture,
}

pub struct PreviewDepartureUseCase {
    departure_repository: Arc<dyn DepartureRepository>,
    members: Arc<dyn MemberDirectory>,
    agency_copy_days: Option<i64>,
    is_delivery_paused: bool,
    has_waiting_term: bool,
    has_referrals: bool,
}

impl PreviewDepartureUseCase {
    pub fn new(
        departure_repository: Arc<dyn DepartureRepository>,
        members: Arc<dyn MemberDirectory>,
        agency_copy_days: Option<i64>,
        is_delivery_paused: bool,
        has_waiting_term: bool,
        has_referrals: bool,
    ) -> Self {
        Self {
            departure_repository,
            members,
            agency_copy_days,
            is_delivery_paused,
            has_waiting_term,
            has_referrals,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        member_id: Option<Uuid>,
    ) -> Result<PreviewDepartureResponse, UseCaseError> {
        let member = who_leaves(self.members.as_ref(), actor, member_id).await?;
        let hold_days = self
            .members
            .accepted_hold_days(actor.workspace_id(), member.id)
            .await?;
        let snapshot = self
            .departure_repository
            .snapshot(actor.into(), (&member).into(), None)
            .await?;
        let today = clock::business_date(clock::now());
        let version = version_of(&snapshot, hold_days, today);
        let (reviews, repeated_reviews) = snapshot.reviews;
        let plan = Plan::new(snapshot, today);

        let held = plan.deals.iter().filter_map(|(deal, fate)| match fate {
            DealFate::Held(facts) => Some((deal, facts)),
            _ => None,
        });
        let held_total = held.clone().count();
        let held_deals = held
            .take(SHOWN_DEALS)
            .map(|(deal, facts)| held_deal(deal, facts))
            .collect();
        let held_customers: Vec<_> = plan
            .mine()
            .filter(|contact| plan.held.contains(&contact.id))
            .map(|contact| (contact, plan.waiting_deals_of(contact.id).count()))
            .filter(|(_, total)| *total > 0)
            .collect();
        let held_customers_total = held_customers.len();
        let held_customers = held_customers
            .into_iter()
            .take(SHOWN_DEALS)
            .map(|(contact, other_deals_total)| HeldCustomer {
                id: contact.id,
                name: contact.name.clone(),
                other_deals: plan
                    .waiting_deals_of(contact.id)
                    .take(SHOWN_OTHER_DEALS)
                    .map(shown)
                    .collect(),
                other_deals_total,
            })
            .collect();
        let mut contestable_deals: Vec<_> = plan
            .deals
            .iter()
            .filter(|(_, fate)| !matches!(fate, DealFate::Held(_)))
            .filter_map(|(deal, _)| contestable(deal, today))
            .collect();
        let contestable_total = contestable_deals.len();
        contestable_deals.truncate(SHOWN_DEALS);
        let is_about_another = actor.agency_member_id() != Some(member.id);
        // About somebody else, a date would tell the agency that they have no individual account.
        let documents_kept_until = if self.has_waiting_term
            && !is_about_another
            && plan.going().next().is_some()
            && self
                .members
                .individual_account_of(actor.user_id())
                .await?
                .is_none()
        {
            Some(WaitingTerm::since(today).last_day(today))
        } else {
            None
        };
        Ok(PreviewDepartureResponse {
            version,
            member: is_about_another.then_some(AboutTheMember {
                id: member.id,
                name: member.name,
                reviews,
                repeated_reviews,
            }),
            goes: Amount {
                customers: plan.going().count(),
                deals: plan
                    .seen_going_deals()
                    .filter(|deal| !plan.waits(deal))
                    .count(),
            },
            held: Amount {
                customers: plan.mine().count() - plan.going().count(),
                deals: held_total,
            },
            stays: Amount {
                customers: plan.staying().count(),
                deals: plan.staying_deals().count(),
            },
            hold_days,
            held_until: hold_days
                .filter(|_| held_total > 0)
                .map(|days| today + Duration::days(days)),
            documents_kept_until,
            attended_by_colleagues: plan
                .mine()
                .filter(|contact| contact.has_another_assignee)
                .count(),
            removed_customers: plan
                .contacts
                .iter()
                .filter(|contact| contact.is_mine && contact.is_removed)
                .count(),
            held_deals,
            held_customers,
            held_customers_total,
            contestable_deals,
            contestable_total,
            agency_copy_days: self.agency_copy_days,
            is_delivery_paused: self.is_delivery_paused,
            has_referrals: self.has_referrals,
            properties: PropertiesAtDeparture {
                goes: plan.going_properties().collect(),
                held: plan.waiting_properties().collect(),
                stays: plan.staying_properties().collect(),
                removed: plan
                    .properties_of_the_broker()
                    .filter(|property| property.is_removed)
                    .count(),
                leaves_private_notes: plan
                    .properties_of_the_broker()
                    .any(|property| !property.is_removed && property.has_private_notes),
            },
        })
    }
}

fn shown(deal: &DepartureDeal) -> DealShown {
    DealShown {
        id: deal.id,
        is_seen: deal.is_seen,
        property_title: deal.property_title.clone().filter(|_| deal.is_seen),
        contact: deal.main_contact_id.zip(deal.main_contact_name.clone()),
    }
}

fn held_deal(deal: &DepartureDeal, facts: &[HoldFact]) -> HeldDeal {
    let how_it_ended = if deal.at_departure.is_removed {
        HoldEnd::Removed
    } else if deal.at_departure.stage == StageKind::Lost {
        HoldEnd::Lost
    } else {
        HoldEnd::Withdrawn
    };
    HeldDeal {
        deal: shown(deal),
        is_customer_mine: deal.at_departure.is_main_customer_of_the_broker,
        reasons: facts
            .iter()
            .map(|fact| HeldReason {
                reason: fact.reason,
                recorded_on: clock::business_date(fact.recorded_at),
                ended: fact
                    .ended_at
                    .map(|at| (clock::business_date(at), how_it_ended)),
            })
            .collect(),
    }
}

/// Someone else ended what would hold it, in the last 30 days.
pub fn contestable(deal: &DepartureDeal, today: Date) -> Option<ContestableDeal> {
    let is_lost = deal.at_departure.stage == StageKind::Lost;
    if deal.at_departure.is_removed || deal.at_departure.stage == StageKind::Closed {
        return None;
    }
    let ended_at = deal
        .ended_by_others
        .iter()
        .filter(|fact| is_lost || fact.reason == HoldReason::Documentation)
        .filter_map(|fact| fact.ended_at)
        .filter(|at| still_counts(*at, today))
        .max()?;
    Some(ContestableDeal {
        deal: shown(deal),
        reason: if is_lost {
            ContestReason::Lost
        } else {
            ContestReason::LeftDocumentation
        },
        happened_on: clock::business_date(ended_at),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rented_property_comes_first_even_when_it_is_the_last_of_too_many() {
        let properties: Vec<_> = (1..=SHOWN_PROPERTIES + 1)
            .map(|number| DepartureProperty {
                id: Uuid::now_v7(),
                code: format!("IM-{number:04}"),
                title: "Casa inventada".into(),
                city: "Cidade inventada".into(),
                is_of_the_agency: false,
                is_removed: false,
                has_rental_in_force: number == SHOWN_PROPERTIES + 1,
                has_private_notes: false,
                contact_ids: vec![],
                mark: String::new(),
            })
            .collect();

        let shown: PropertiesShown = properties.iter().collect();

        let codes: Vec<_> = shown
            .first
            .iter()
            .map(|property| property.code.as_str())
            .collect();
        assert_eq!((shown.total, codes.len()), (101, 100));
        assert_eq!(codes[..2], ["IM-0101", "IM-0001"]);
        assert_eq!(codes[99], "IM-0099");
    }
}
