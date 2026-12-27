use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, clock};
use time::{Date, Duration, OffsetDateTime, Time};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::{Deal, DealData, DealEnding, DealParty, Lead, PartyIdentity};
use crate::enterprise::value_objects::{
    FunnelKind, LeadSource, MissingDealField, MissingPartyField, PartyRole, StageKind, WhatsApp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssigneeFilter {
    User(Uuid),
    NobodyOf(Vec<Uuid>),
    NoMatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFilter {
    Is(LeadSource),
    NotInformed,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct DealFilter {
    pub assignee: Option<AssigneeFilter>,
    pub label_id: Option<Uuid>,
    pub source: Option<SourceFilter>,
    pub property: Option<String>,
    pub customer: Option<String>,
    pub contact_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
    pub development_id: Option<Uuid>,
    pub stage_id: Option<Uuid>,
    /// None: the deals of both.
    pub funnel: Option<FunnelKind>,
    pub stopped_since: Option<OffsetDateTime>,
    /// Only with an entry from a form after this that nobody acted on.
    pub new_since: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DealSort {
    #[default]
    LastChange,
    HighestValue,
    LowestValue,
    DueDate,
    Board,
    LongestStopped,
    LongestWaiting,
    /// Then the last changed.
    OpenFirst,
}

/// Of the deals that the filter and the reach of the person leave, in all the pages. The lost ones are the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DealTotals {
    pub total: u64,
    pub open: u64,
    pub closed: u64,
}

#[derive(Clone, PartialEq, Eq)]
pub struct CardLabel {
    pub id: Uuid,
    pub name: String,
    pub color: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct NextAction {
    pub id: Uuid,
    pub action: String,
    pub due_on: Date,
    pub due_time: Option<Time>,
}

impl NextAction {
    fn is_late(&self, now: OffsetDateTime) -> bool {
        self.due_on < clock::business_date(now)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct DealCard {
    pub id: Uuid,
    pub version: i64,
    pub stage_id: Uuid,
    pub stage_kind: StageKind,
    pub funnel: FunnelKind,
    pub contact_id: Uuid,
    pub customer_name: String,
    pub property_title: Option<String>,
    pub floor_plan_id: Option<Uuid>,
    pub value_cents: Option<i64>,
    pub ending: Option<DealEnding>,
    pub due_on: Option<Date>,
    pub labels: Vec<CardLabel>,
    pub next_action: Option<NextAction>,
    pub assignees: Vec<Uuid>,
    pub checklist_done: i64,
    pub checklist_total: i64,
    pub possible_duplicate: bool,
    /// The last day of the hold, while a broker who left holds it.
    pub held_until: Option<Date>,
    /// Of the customer of `DealFilter::contact_id`, and only in the list.
    pub contact_role: Option<PartyRole>,
    /// Who wrote the first entry that nobody acted on, and when. Only in the list with `DealFilter::new_since`.
    pub waiting_name: Option<String>,
    pub waiting_since: Option<OffsetDateTime>,
    pub last_movement_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl DealCard {
    pub fn is_late(&self, now: OffsetDateTime) -> bool {
        self.stage_kind.is_open()
            && (self
                .due_on
                .is_some_and(|due_on| due_on < clock::business_date(now))
                || self
                    .next_action
                    .as_ref()
                    .is_some_and(|next| next.is_late(now)))
    }

    pub fn stopped_days(&self, now: OffsetDateTime, stopped_after: Duration) -> Option<i64> {
        let idle = now - self.last_movement_at;
        (self.stage_kind.is_open() && idle >= stopped_after).then(|| idle.whole_days())
    }
}

pub struct BoardPage {
    pub stage_id: Uuid,
    pub total: u64,
    pub cards: Vec<DealCard>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct PartyDetail {
    pub party: DealParty,
    pub has_full_access: bool,
    pub name: String,
    /// None when this customer left with a broker.
    pub whatsapp: Option<WhatsApp>,
    pub left_on: Option<Date>,
    pub version: i64,
    pub first_contact_on: Date,
    pub identity: PartyIdentity,
}

impl PartyDetail {
    fn missing_to_buy(&self) -> Vec<MissingPartyField> {
        let missing = self.identity.missing_to_buy();
        if self.has_full_access || missing.is_empty() {
            return missing;
        }
        vec![MissingPartyField::Restricted]
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct DealDetail {
    pub deal: Deal,
    pub card: DealCard,
    pub parties: Vec<PartyDetail>,
    pub leads: Vec<Lead>,
    pub created_at: OffsetDateTime,
    /// Closing it, the reader confirms that the data of somebody asked to be erased stays.
    pub erasure_request_ids: Vec<Uuid>,
    pub hold: Option<DealHold>,
}

/// The deal stays because of a broker who left the agency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DealHold {
    /// The last day.
    pub until: Date,
    /// The person who left, who may have come back with another membership.
    pub user_id: Uuid,
    /// Ending the hold takes a customer out of the agency: no other deal holds them.
    pub customer_leaves: bool,
    /// The ones of this deal among them.
    pub leaving_contact_ids: Vec<Uuid>,
    /// Someone who is not in this deal leaves too: they were taken out of it, or of another held one.
    pub leaves_outside_deal: bool,
    /// Ending the hold, but for closing the deal, takes the deal out of the agency.
    pub deal_leaves: bool,
    /// Ending the hold takes a property of the broker out of the agency. Which one is not said: the reader may not see it.
    pub property_leaves: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct MissingToClose {
    pub deal: Vec<MissingDealField>,
    pub contacts: Vec<MissingParty>,
}

impl MissingToClose {
    pub fn is_empty(&self) -> bool {
        self.deal.is_empty() && self.contacts.is_empty()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct MissingParty {
    pub contact_id: Uuid,
    pub name: String,
    pub fields: Vec<MissingPartyField>,
}

impl DealDetail {
    pub fn buying(&self) -> impl Iterator<Item = &PartyDetail> {
        self.parties
            .iter()
            .filter(|detail| matches!(detail.party.role, PartyRole::Buyer | PartyRole::CoBuyer))
    }

    /// Of a sale. A rental has none of it to confirm.
    pub fn missing_to_close(&self, data: &DealData) -> MissingToClose {
        if self.card.funnel == FunnelKind::Rent {
            return MissingToClose::default();
        }
        let has_buyer = data
            .parties
            .iter()
            .any(|party| party.role == PartyRole::Buyer);
        let deal = [
            (
                MissingDealField::PropertyTitle,
                data.property.title.is_none(),
            ),
            (
                MissingDealField::ValueCents,
                data.value_cents.unwrap_or_default() == 0,
            ),
            (MissingDealField::Fee, data.fee.is_none()),
            (MissingDealField::Buyer, !has_buyer),
        ];
        MissingToClose {
            deal: deal
                .into_iter()
                .filter_map(|(field, is_missing)| is_missing.then_some(field))
                .collect(),
            contacts: self
                .buying()
                .map(|detail| MissingParty {
                    contact_id: detail.party.contact_id,
                    name: detail.name.clone(),
                    fields: detail.missing_to_buy(),
                })
                .filter(|missing| !missing.fields.is_empty())
                .collect(),
        }
    }

    /// `None` for a sale registered late: the first contact is the day of the registration, after the closing.
    pub fn days_to_close(&self) -> Option<i64> {
        let closing = self.deal.closing()?;
        let main = self.deal.main_contact_id()?;
        self.parties
            .iter()
            .find(|detail| detail.party.contact_id == main && detail.has_full_access)
            .map(|detail| (closing.closed_on - detail.first_contact_on).whole_days())
            .filter(|days| *days >= 0)
    }
}

#[async_trait]
pub trait DealQuery: Send + Sync {
    async fn board(
        &self,
        scope: Scope,
        filter: &DealFilter,
        cards_per_stage: i64,
    ) -> Result<Vec<BoardPage>, UseCaseError>;

    async fn list(
        &self,
        scope: Scope,
        filter: &DealFilter,
        sort: DealSort,
        page: PageRequest,
    ) -> Result<(Vec<DealCard>, DealTotals), UseCaseError>;

    async fn detail(&self, scope: Scope, id: Uuid) -> Result<Option<DealDetail>, UseCaseError>;
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime, time};

    use super::*;
    use crate::application::queries::fakes::card;

    const NOW: OffsetDateTime = datetime!(2026-12-22 15:00:59 UTC);
    const WEEK: Duration = Duration::days(7);

    #[test]
    fn an_open_deal_is_late_by_its_due_date_or_by_its_next_action() {
        let next = |due_on, due_time| {
            Some(NextAction {
                id: Uuid::now_v7(),
                action: "Ligar".into(),
                due_on,
                due_time,
            })
        };
        let today = date!(2026 - 12 - 22);
        let yesterday = date!(2026 - 12 - 21);
        for (due_on, next_action, late) in [
            (None, None, false),
            (Some(today), next(today, None), false),
            (Some(yesterday), None, true),
            (None, next(yesterday, None), true),
            (None, next(yesterday, Some(time!(23:59))), true),
            (None, next(today, Some(time!(11:59))), false),
        ] {
            let open = DealCard {
                due_on,
                next_action,
                ..card(StageKind::Open, NOW)
            };
            assert_eq!(open.is_late(NOW), late);
            for stage_kind in [StageKind::Closed, StageKind::Lost] {
                let ended = DealCard {
                    stage_kind,
                    ..open.clone()
                };
                assert!(!ended.is_late(NOW));
            }
        }
    }

    #[test]
    fn an_open_deal_is_stopped_after_the_configured_days() {
        let idle = |kind, time: Duration| card(kind, NOW - time).stopped_days(NOW, WEEK);
        assert_eq!(idle(StageKind::New, WEEK - Duration::SECOND), None);
        assert_eq!(idle(StageKind::New, WEEK), Some(7));
        assert_eq!(idle(StageKind::Open, Duration::hours(9 * 24 + 5)), Some(9));
        assert_eq!(idle(StageKind::Closed, WEEK * 2), None);
        assert_eq!(idle(StageKind::Lost, WEEK * 2), None);
    }
}
