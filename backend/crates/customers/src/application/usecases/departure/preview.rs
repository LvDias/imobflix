use std::sync::Arc;

use aws_lc_rs::digest::{SHA256, digest};
use shared_kernel::{Actor, UseCaseError, clock};
use time::{Date, Duration};
use uuid::Uuid;

use super::{Plan, who_leaves};
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{DepartureDeal, DepartureRepository};
use crate::enterprise::entities::{DealFate, HoldFact, HoldReason, still_counts};
use crate::enterprise::value_objects::StageKind;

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
    /// None also when the reader cannot open the deal.
    pub property_title: Option<String>,
    /// None when the reader does not see the main customer.
    pub contact: Option<(Uuid, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldDeal {
    pub deal: DealShown,
    pub is_customer_mine: bool,
    pub reasons: Vec<HeldReason>,
    pub other_deals: Vec<DealShown>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContestReason {
    Lost,
    LeftDocumentation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestableDeal {
    pub deal: DealShown,
    pub reason: ContestReason,
    pub happened_on: Date,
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
    pub attended_by_colleagues: usize,
    pub removed_customers: usize,
    pub held_deals: Vec<HeldDeal>,
    pub contestable_deals: Vec<ContestableDeal>,
}

pub struct PreviewDepartureUseCase {
    departure_repository: Arc<dyn DepartureRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl PreviewDepartureUseCase {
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
        let seen = format!("{today}|{hold_days:?}|{snapshot:?}");
        let version = digest(&SHA256, seen.as_bytes())
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let (reviews, repeated_reviews) = snapshot.reviews;
        let plan = Plan::new(snapshot, today);

        let held_deals: Vec<_> = plan
            .deals
            .iter()
            .filter_map(|(deal, fate)| match fate {
                DealFate::Held(facts) => Some(held_deal(&plan, deal, facts)),
                _ => None,
            })
            .collect();
        let is_about_another = actor.agency_member_id() != Some(member.id);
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
                deals: plan.going_deals().filter(|deal| !plan.waits(deal)).count(),
            },
            held: Amount {
                customers: plan.mine().count() - plan.going().count(),
                deals: held_deals.len(),
            },
            stays: Amount {
                customers: plan.staying().count(),
                deals: plan.staying_deals().count(),
            },
            hold_days,
            held_until: hold_days
                .filter(|_| !held_deals.is_empty())
                .map(|days| today + Duration::days(days)),
            attended_by_colleagues: plan
                .mine()
                .filter(|contact| contact.has_another_assignee)
                .count(),
            removed_customers: plan
                .contacts
                .iter()
                .filter(|contact| contact.is_mine && contact.is_removed)
                .count(),
            contestable_deals: plan
                .deals
                .iter()
                .filter(|(_, fate)| !matches!(fate, DealFate::Held(_)))
                .filter_map(|(deal, _)| contestable(deal, today))
                .collect(),
            held_deals,
        })
    }
}

fn shown(deal: &DepartureDeal) -> DealShown {
    DealShown {
        id: deal.id,
        property_title: deal.property_title.clone().filter(|_| deal.is_seen),
        contact: deal.main_contact_id.zip(deal.main_contact_name.clone()),
    }
}

fn held_deal(plan: &Plan, deal: &DepartureDeal, facts: &[HoldFact]) -> HeldDeal {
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
        other_deals: plan
            .going_deals()
            .filter(|other| {
                other
                    .main_contact_id
                    .is_some_and(|main| deal.contact_ids.contains(&main))
            })
            .map(shown)
            .collect(),
    }
}

/// Someone else ended what would hold it, in the last 30 days.
fn contestable(deal: &DepartureDeal, today: Date) -> Option<ContestableDeal> {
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
