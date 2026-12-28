use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError};
use time::{Date, OffsetDateTime, Time};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::{
    Member, RegisteredDevelopment, RegisteredFloorPlan, RegisteredProperty,
};
use crate::application::queries::{
    CardLabel, DealSort, DealTotals, MissingParty, MissingToClose, NextAction, PartyDetail,
    SourceFilter,
};
use crate::application::usecases::deal::board::BoardColumn;
use crate::application::usecases::deal::get::DealView;
use crate::application::usecases::deal::place::PlaceDealRequest;
use crate::application::usecases::deal::register::{CardCustomer, RegisterDealRequest};
use crate::application::usecases::deal::update::DealChanges;
use crate::application::usecases::deal::{AssigneeChoice, CardView, DealSearch};
use crate::enterprise::entities::{Deal, DealEnding, DealParty};
use crate::enterprise::value_objects::{Fee, FeePercentage, LeadIntent, LeadSource, Placement};
use crate::infra::http::lead::LeadDto;
use crate::infra::http::options::{
    ChosenOwnershipDto, FunnelKindDto, LeadIntentDto, LeadSourceDto, LossReasonDto,
    MissingDealFieldDto, MissingPartyFieldDto, PartyRoleDto, PropertyUseDto, iso_date, sent,
    sent_date,
};
use crate::infra::http::stage::{StageDto, rental};

#[derive(Serialize, ToSchema)]
struct CardCustomerDto {
    contact_id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
struct CardLabelDto {
    id: Uuid,
    name: String,
    #[schema(example = "blue")]
    color: String,
}

impl From<CardLabel> for CardLabelDto {
    fn from(label: CardLabel) -> Self {
        Self {
            id: label.id,
            name: label.name,
            color: label.color,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct NextActionDto {
    id: Uuid,
    action: String,
    #[serde(with = "iso_date")]
    due_on: Date,
    #[serde(serialize_with = "hour_and_minute")]
    #[schema(value_type = Option<String>, example = "14:30")]
    due_time: Option<Time>,
}

fn hour_and_minute<S: serde::Serializer>(
    time: &Option<Time>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    time.map(|time| format!("{:02}:{:02}", time.hour(), time.minute()))
        .serialize(serializer)
}

impl From<NextAction> for NextActionDto {
    fn from(next: NextAction) -> Self {
        Self {
            id: next.id,
            action: next.action,
            due_on: next.due_on,
            due_time: next.due_time,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct AssigneeDto {
    #[schema(value_type = Uuid)]
    id: Uuid,
    name: String,
}

impl From<Member> for AssigneeDto {
    fn from(member: Member) -> Self {
        Self {
            id: member.id,
            name: member.name,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ChecklistCountDto {
    done: i64,
    total: i64,
}

#[derive(Serialize, ToSchema)]
pub struct DealCardDto {
    id: Uuid,
    version: i64,
    stage_id: Uuid,
    /// Only when it is of the rental funnel.
    #[serde(skip_serializing_if = "Option::is_none")]
    funnel: Option<FunnelKindDto>,
    customer: CardCustomerDto,
    property_title: Option<String>,
    value_cents: Option<i64>,
    #[serde(with = "iso_date::option")]
    closed_on: Option<Date>,
    loss_reason: Option<LossReasonDto>,
    #[serde(with = "iso_date::option")]
    due_on: Option<Date>,
    /// Only on the web, for who has property:read. Absent without a floor plan, when it or its development was removed, in an agency, and while developments are turned off.
    #[serde(skip_serializing_if = "Option::is_none")]
    linked_floor_plan_id: Option<Uuid>,
    /// The floor plan that was chosen was removed. False wherever linked_floor_plan_id is absent for another reason.
    has_removed_floor_plan: bool,
    labels: Vec<CardLabelDto>,
    next_action: Option<NextActionDto>,
    assignees: Vec<AssigneeDto>,
    checklist: ChecklistCountDto,
    possible_duplicate: bool,
    /// Only while the deal stays because of a broker who left the agency: the last day.
    #[schema(format = Date)]
    #[serde(skip_serializing_if = "Option::is_none")]
    held_until: Option<String>,
    /// Only in listDeals with contact_id: the role of that customer in this deal.
    #[serde(skip_serializing_if = "Option::is_none")]
    contact_role: Option<PartyRoleDto>,
    /// Only in listDeals with new_leads: who wrote at waiting_since, who may not be the main customer of the deal.
    #[serde(skip_serializing_if = "Option::is_none")]
    waiting_name: Option<String>,
    /// Only in listDeals with new_leads: when the person wrote, the first time that nobody acted on.
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    waiting_since: Option<OffsetDateTime>,
    is_late: bool,
    #[schema(example = 9)]
    stopped_days: Option<i64>,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

impl From<CardView> for DealCardDto {
    fn from(view: CardView) -> Self {
        let (card, plan) = (view.card, view.floor_plan);
        let (closed_on, loss_reason) = ended(card.ending);
        Self {
            id: card.id,
            version: card.version,
            stage_id: card.stage_id,
            funnel: rental(card.funnel),
            customer: CardCustomerDto {
                contact_id: card.contact_id,
                name: card.customer_name,
            },
            property_title: card.property_title,
            value_cents: card.value_cents,
            closed_on,
            loss_reason,
            due_on: card.due_on,
            linked_floor_plan_id: plan.filter(|plan| !plan.is_removed).map(|plan| plan.id),
            has_removed_floor_plan: plan.is_some_and(|plan| plan.is_removed),
            labels: card.labels.into_iter().map(Into::into).collect(),
            next_action: card.next_action.map(Into::into),
            assignees: view.assignees.into_iter().map(Into::into).collect(),
            checklist: ChecklistCountDto {
                done: card.checklist_done,
                total: card.checklist_total,
            },
            possible_duplicate: card.possible_duplicate,
            held_until: card.held_until.map(|date| date.to_string()),
            contact_role: card.contact_role.map(Into::into),
            waiting_name: card.waiting_name,
            waiting_since: card.waiting_since,
            is_late: view.is_late,
            stopped_days: view.stopped_days,
            updated_at: card.updated_at,
        }
    }
}

fn ended(ending: Option<DealEnding>) -> (Option<Date>, Option<LossReasonDto>) {
    match ending {
        Some(DealEnding::Closed(closing)) => (Some(closing.closed_on), None),
        Some(DealEnding::Lost(reason)) => (None, Some(reason.into())),
        None => (None, None),
    }
}

#[derive(Serialize, ToSchema)]
pub struct DealListResponse {
    pub data: Vec<DealCardDto>,
    pub meta: PageMeta,
    pub counts: DealCountsDto,
}

/// Of what `meta.total` counts, in all the pages. The lost ones are the rest.
#[derive(Serialize, ToSchema)]
pub struct DealCountsDto {
    #[schema(minimum = 0)]
    open: u64,
    #[schema(minimum = 0)]
    closed: u64,
}

impl From<DealTotals> for DealCountsDto {
    fn from(DealTotals { open, closed, .. }: DealTotals) -> Self {
        Self { open, closed }
    }
}

#[derive(Serialize, ToSchema)]
pub struct BoardColumnDto {
    stage: StageDto,
    #[schema(minimum = 0)]
    total: u64,
    #[schema(max_items = 30)]
    deals: Vec<DealCardDto>,
}

impl From<BoardColumn> for BoardColumnDto {
    fn from(column: BoardColumn) -> Self {
        Self {
            stage: column.stage.into(),
            total: column.total,
            deals: column.cards.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct BoardResponse {
    pub data: Vec<BoardColumnDto>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(
    description = "Only in an agency. deal: this person sees the customer only through this deal"
)]
pub enum PartyAccessDto {
    Full,
    Deal,
}

impl From<bool> for PartyAccessDto {
    fn from(has_full_access: bool) -> Self {
        if has_full_access {
            Self::Full
        } else {
            Self::Deal
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "whatsapp is null when this customer left the agency with a broker")]
struct DealPartyDto {
    contact_id: Uuid,
    role: PartyRoleDto,
    name: String,
    whatsapp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    access: Option<PartyAccessDto>,
    is_main: bool,
    /// When this customer left the agency with the broker who brought them. Null for everybody else.
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    left_on: Option<Date>,
}

#[derive(Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum TypedFeeDto {
    AmountCents,
    Percentage,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "typed is the one that rules; the other is calculated from value_cents, and is null while it cannot be"
)]
struct FeeDto {
    typed: TypedFeeDto,
    amount_cents: Option<i64>,
    #[schema(example = "2.6000")]
    percentage: Option<String>,
}

impl FeeDto {
    fn new(fee: Fee, value_cents: Option<i64>) -> Self {
        Self {
            typed: match fee {
                Fee::Amount(_) => TypedFeeDto::AmountCents,
                Fee::Percentage(_) => TypedFeeDto::Percentage,
            },
            amount_cents: fee.cents(value_cents),
            percentage: fee
                .percentage(value_cents)
                .map(|percentage| percentage.to_string()),
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(description = "Only the one that was typed; percentage is a text such as 2.6")]
pub enum FeeBody {
    AmountCents(i64),
    Percentage(String),
}

impl TryFrom<FeeBody> for Fee {
    type Error = UseCaseError;

    fn try_from(body: FeeBody) -> Result<Self, Self::Error> {
        Ok(match body {
            FeeBody::AmountCents(cents) => Self::Amount(cents),
            FeeBody::Percentage(value) => Self::Percentage(FeePercentage::parse(&value)?),
        })
    }
}

#[derive(Serialize, ToSchema)]
struct MissingPartyDto {
    contact_id: Uuid,
    name: String,
    fields: Vec<MissingPartyFieldDto>,
}

impl From<MissingParty> for MissingPartyDto {
    fn from(missing: MissingParty) -> Self {
        Self {
            contact_id: missing.contact_id,
            name: missing.name,
            fields: missing.fields.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MissingToCloseDto {
    deal: Vec<MissingDealFieldDto>,
    contacts: Vec<MissingPartyDto>,
}

impl From<MissingToClose> for MissingToCloseDto {
    fn from(missing: MissingToClose) -> Self {
        Self {
            deal: missing.deal.into_iter().map(Into::into).collect(),
            contacts: missing.contacts.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct LinkedPropertyDto {
    id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    is_removed: bool,
    /// Only when true: it waits to leave with its broker, and nothing new takes it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    is_leaving: bool,
    /// The property has owners and none of them is in the deal. Closing it like this is allowed, after a warning. Null in an agency, for who does not see the owners of this property, whether or not it has any.
    lacks_owner_in_deal: Option<bool>,
    /// Only in an agency: the name of who captured the property, when they do not see this deal and follow its stage. Null when nobody does.
    #[serde(skip_serializing_if = "Option::is_none")]
    captor_follows: Option<Option<String>>,
}

impl LinkedPropertyDto {
    fn new(
        property: RegisteredProperty,
        parties: &[DealParty],
        captor_follows: Option<Option<String>>,
    ) -> Self {
        let parties: Vec<_> = parties.iter().map(|party| party.contact_id).collect();
        Self {
            lacks_owner_in_deal: property.lacks_owner_in(&parties),
            id: property.id,
            code: property.code,
            is_removed: property.is_removed,
            is_leaving: property.is_leaving,
            captor_follows,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum LinkedDevelopmentPriceStateDto {
    InForce,
    Expired,
}

#[derive(Serialize, ToSchema)]
struct LinkedFloorPlanDto {
    id: Uuid,
    name: String,
    is_removed: bool,
}

/// Of the last price list that started. This deal does not follow it.
#[derive(Serialize, ToSchema)]
struct LinkedDevelopmentPriceDto {
    price_cents: i64,
    state: LinkedDevelopmentPriceStateDto,
    /// The last day of the list, which still counts.
    #[serde(with = "iso_date::option")]
    ends_on: Option<Date>,
}

#[derive(Serialize, ToSchema)]
struct LinkedDevelopmentDto {
    id: Uuid,
    name: String,
    developer_name: String,
    is_removed: bool,
    /// Null while it was not chosen.
    floor_plan: Option<LinkedFloorPlanDto>,
    /// Its number and situation are in getUnit, and the text of the deal never has them. Null while units are turned off.
    unit_id: Option<Uuid>,
    /// Only in an open deal with a floor plan that has a price.
    current_price: Option<LinkedDevelopmentPriceDto>,
}

impl LinkedDevelopmentDto {
    fn new(development: RegisteredDevelopment, unit_id: Option<Uuid>, is_open: bool) -> Self {
        let is_offered =
            |plan: &&RegisteredFloorPlan| is_open && !development.is_removed && !plan.is_removed;
        let plan = development.floor_plan.as_ref();
        let price = plan.filter(is_offered).and_then(|plan| plan.price);
        Self {
            current_price: price.map(|price| LinkedDevelopmentPriceDto {
                price_cents: price.price_cents,
                state: match price.is_in_force {
                    true => LinkedDevelopmentPriceStateDto::InForce,
                    false => LinkedDevelopmentPriceStateDto::Expired,
                },
                ends_on: price.ends_on,
            }),
            floor_plan: development.floor_plan.map(|plan| LinkedFloorPlanDto {
                id: plan.id,
                name: plan.name,
                is_removed: plan.is_removed,
            }),
            unit_id,
            id: development.id,
            name: development.name,
            developer_name: development.developer_name,
            is_removed: development.is_removed,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "fee is absent without deal:close, and contract_url without customer:document. missing is null when the deal is closed or lost, and empty in a rental, which asks only for the day. days_to_close counts from the first contact of the main customer. linked_property is the registered property this deal took its data from, null when there is none or the reader does not see properties: the data here is a copy, and does not follow it. linked_development is the same for a development, and a deal never has both. It is null outside the web, in an agency, without property:read and while developments are turned off, and then a link that exists stays as it is"
)]
pub struct DealDto {
    id: Uuid,
    version: i64,
    stage_id: Uuid,
    /// Only when it is of the rental funnel. It never changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    funnel: Option<FunnelKindDto>,
    linked_property: Option<LinkedPropertyDto>,
    /// Only in an agency: the deal is linked to a property that was removed or that the reader does not see, and the answer does not say which. property_id null takes the link away.
    is_link_unavailable: bool,
    linked_development: Option<LinkedDevelopmentDto>,
    property_title: Option<String>,
    development: Option<String>,
    floor_plan: Option<String>,
    property_use: Option<PropertyUseDto>,
    property_type: Option<String>,
    value_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<FeeDto>)]
    fee: Option<Option<FeeDto>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>)]
    contract_url: Option<Option<String>>,
    #[serde(with = "iso_date::option")]
    closed_on: Option<Date>,
    #[schema(example = 84)]
    days_to_close: Option<i64>,
    loss_reason: Option<LossReasonDto>,
    missing: Option<MissingToCloseDto>,
    description: Option<String>,
    #[serde(with = "iso_date::option")]
    due_on: Option<Date>,
    parties: Vec<DealPartyDto>,
    assignees: Vec<AssigneeDto>,
    labels: Vec<CardLabelDto>,
    leads: Vec<LeadDto>,
    possible_duplicate: bool,
    is_late: bool,
    stopped_days: Option<i64>,
    external_reference: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
    /// The open requests to erase a customer of this deal, or an owner of its property, that closing it holds for 5 years. Not empty: warn before the reader closes it, and send the ids back in the closing.
    erasure_request_ids: Vec<Uuid>,
    /// Only while the deal stays because of a broker who left the agency.
    #[serde(skip_serializing_if = "Option::is_none")]
    hold: Option<DealHoldDto>,
}

#[derive(Serialize, ToSchema)]
pub struct DealHoldDto {
    /// The last day the deal can close. The day after, it is not held any more.
    #[serde(with = "iso_date")]
    until: Date,
    /// Who left the agency.
    broker_name: Option<String>,
    /// Closing it, marking it lost or releasing it takes a customer out of the agency: warn, and send confirms_customer_leaves.
    customer_leaves: bool,
    /// The customers of this deal who leave the agency when its hold ends.
    leaving_contact_ids: Vec<Uuid>,
    /// Someone who is not in this deal leaves the agency too. Who is not said.
    leaves_outside_deal: bool,
    /// Marking it lost, releasing it or the end of the term takes the deal out of the agency, also when the customer
    /// stays for another held deal: warn, and send confirms_deal_leaves. Closing never does.
    deal_leaves: bool,
    /// Closing it, marking it lost or releasing it also takes a property of the broker out of the agency: warn, and
    /// send confirms_property_leaves. Which one is not said.
    property_leaves: bool,
}

impl From<DealView> for DealDto {
    fn from(view: DealView) -> Self {
        let DealView {
            detail,
            card,
            missing,
            linked_property,
            is_link_unavailable,
            followed_by,
            linked_development,
            linked_unit_id,
            shows_fee,
            shows_contract,
            is_in_agency,
            hold,
        } = view;
        let days_to_close = detail.days_to_close();
        let (closed_on, loss_reason) = ended(detail.deal.data().ending);
        let main = detail.deal.main_contact_id();
        let data = detail.deal.data().clone();
        let party = |detail: PartyDetail| DealPartyDto {
            contact_id: detail.party.contact_id,
            role: detail.party.role.into(),
            name: detail.name,
            whatsapp: detail.whatsapp.map(|value| value.as_e164().to_string()),
            access: is_in_agency.then(|| detail.has_full_access.into()),
            is_main: main == Some(detail.party.contact_id),
            left_on: detail.left_on,
        };
        Self {
            id: detail.deal.id(),
            version: detail.deal.version(),
            stage_id: data.stage_id,
            funnel: rental(card.card.funnel),
            linked_property: linked_property.map(|property| {
                let captor_follows = is_in_agency.then_some(followed_by);
                LinkedPropertyDto::new(property, &data.parties, captor_follows)
            }),
            is_link_unavailable,
            linked_development: linked_development.map(|development| {
                LinkedDevelopmentDto::new(development, linked_unit_id, data.ending.is_none())
            }),
            property_title: data.property.title,
            development: data.property.development,
            floor_plan: data.property.floor_plan,
            property_use: data.property.property_use.map(Into::into),
            property_type: data.property.property_type,
            value_cents: data.value_cents,
            fee: shows_fee.then(|| data.fee.map(|fee| FeeDto::new(fee, data.value_cents))),
            contract_url: shows_contract.then_some(data.contract_url),
            closed_on,
            days_to_close,
            loss_reason,
            missing: missing.map(Into::into),
            description: data.description,
            due_on: data.due_on,
            parties: detail.parties.into_iter().map(party).collect(),
            assignees: card.assignees.into_iter().map(Into::into).collect(),
            labels: card.card.labels.into_iter().map(Into::into).collect(),
            leads: detail.leads.into_iter().map(Into::into).collect(),
            possible_duplicate: card.card.possible_duplicate,
            is_late: card.is_late,
            stopped_days: card.stopped_days,
            external_reference: data.external_reference,
            created_at: detail.created_at,
            updated_at: card.card.updated_at,
            erasure_request_ids: detail.erasure_request_ids,
            hold: hold.zip(detail.hold).map(|(shown, hold)| DealHoldDto {
                until: shown.until,
                broker_name: shown.broker_name,
                customer_leaves: hold.customer_leaves,
                leaving_contact_ids: hold.leaving_contact_ids,
                leaves_outside_deal: hold.leaves_outside_deal,
                deal_leaves: hold.deal_leaves,
                property_leaves: hold.property_leaves,
            }),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct DealResponse {
    pub data: DealDto,
}

#[derive(Serialize, ToSchema)]
pub struct SavedDealDto {
    id: Uuid,
    version: i64,
    stage_id: Uuid,
}

#[derive(Serialize, ToSchema)]
pub struct SavedDealResponse {
    data: SavedDealDto,
}

impl From<Deal> for SavedDealResponse {
    fn from(deal: Deal) -> Self {
        Self {
            data: SavedDealDto {
                id: deal.id(),
                version: deal.version(),
                stage_id: deal.data().stage_id,
            },
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BoardQuery {
    assignee: Option<String>,
    label_id: Option<Uuid>,
    source: Option<String>,
    #[param(max_length = 200)]
    property: Option<String>,
    #[param(max_length = 200)]
    customer: Option<String>,
    #[param(inline)]
    funnel: Option<FunnelKindDto>,
}

impl TryFrom<BoardQuery> for DealSearch {
    type Error = UseCaseError;

    fn try_from(query: BoardQuery) -> Result<Self, Self::Error> {
        search(
            query.assignee,
            query.label_id,
            query.source,
            query.property,
            query.customer,
            query.funnel,
        )
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListDealsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    assignee: Option<String>,
    label_id: Option<Uuid>,
    source: Option<String>,
    #[param(max_length = 200)]
    property: Option<String>,
    #[param(max_length = 200)]
    customer: Option<String>,
    #[param(inline)]
    funnel: Option<FunnelKindDto>,
    pub contact_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
    pub development_id: Option<Uuid>,
    pub stage_id: Option<Uuid>,
    pub stopped: Option<bool>,
    pub new_leads: Option<bool>,
    #[param(inline)]
    pub sort: Option<DealSortDto>,
}

impl ListDealsQuery {
    pub fn search(self) -> Result<DealSearch, UseCaseError> {
        search(
            self.assignee,
            self.label_id,
            self.source,
            self.property,
            self.customer,
            self.funnel,
        )
    }
}

fn search(
    assignee: Option<String>,
    label_id: Option<Uuid>,
    source: Option<String>,
    property: Option<String>,
    customer: Option<String>,
    funnel: Option<FunnelKindDto>,
) -> Result<DealSearch, UseCaseError> {
    let invalid = |field| UseCaseError::validation(field, "Parâmetros de consulta inválidos.");
    let assignee = assignee
        .map(|value| match value.as_str() {
            "me" => Ok(AssigneeChoice::Me),
            "nobody" => Ok(AssigneeChoice::Nobody),
            id => Uuid::parse_str(id)
                .map(AssigneeChoice::Member)
                .map_err(|_| invalid("assignee")),
        })
        .transpose()?;
    let source = source
        .map(|value| match value.as_str() {
            "none" => Ok(SourceFilter::NotInformed),
            source => LeadSource::parse(source)
                .map(SourceFilter::Is)
                .ok_or_else(|| invalid("source")),
        })
        .transpose()?;
    Ok(DealSearch {
        assignee,
        label_id,
        source,
        property,
        customer,
        funnel: funnel.map(Into::into),
    })
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DealSortDto {
    LastChange,
    HighestValue,
    LowestValue,
    DueDate,
    Board,
    LongestStopped,
    OpenFirst,
    LongestWaiting,
}

impl From<DealSortDto> for DealSort {
    fn from(sort: DealSortDto) -> Self {
        match sort {
            DealSortDto::LastChange => Self::LastChange,
            DealSortDto::HighestValue => Self::HighestValue,
            DealSortDto::LowestValue => Self::LowestValue,
            DealSortDto::DueDate => Self::DueDate,
            DealSortDto::Board => Self::Board,
            DealSortDto::LongestStopped => Self::LongestStopped,
            DealSortDto::OpenFirst => Self::OpenFirst,
            DealSortDto::LongestWaiting => Self::LongestWaiting,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Either contact_id, for someone already registered, or name and whatsapp, which register a new contact. property_id copies title, use, type and price of a registered property; property_title and value_cents, when sent, win over the copy. development_id, never together with property_id, copies title, development, floor plan, use and type; floor_plan_id is one of its floor plans, and its price is copied only when value_cents is not sent and the price list is in force. action_id is made by the client once per form and content, and repeated until an answer arrives: a repetition by the same person answers the first deal and registers nothing, not even the customer, and 404 when it was removed meanwhile. The same code with another content is 409 refused, and the code of somebody else of the workspace is 404. Without it, every request registers another deal"
)]
pub struct CreateDealBody {
    #[schema(value_type = Option<Uuid>)]
    action_id: Option<Uuid>,
    contact_id: Option<Uuid>,
    name: Option<String>,
    whatsapp: Option<String>,
    ownership: Option<ChosenOwnershipDto>,
    #[schema(value_type = Option<Uuid>)]
    stage_id: Option<Uuid>,
    intent: Option<LeadIntentDto>,
    source: Option<LeadSourceDto>,
    #[schema(value_type = Option<Uuid>)]
    property_id: Option<Uuid>,
    #[schema(value_type = Option<Uuid>)]
    development_id: Option<Uuid>,
    #[schema(value_type = Option<Uuid>)]
    floor_plan_id: Option<Uuid>,
    property_title: Option<String>,
    #[schema(minimum = 0)]
    value_cents: Option<i64>,
}

impl TryFrom<CreateDealBody> for RegisterDealRequest {
    type Error = UseCaseError;

    fn try_from(body: CreateDealBody) -> Result<Self, Self::Error> {
        let customer = match (body.contact_id, body.name, body.whatsapp) {
            (Some(id), None, None) => CardCustomer::Registered(id),
            (Some(_), _, _) => {
                return Err(UseCaseError::validation(
                    "contact_id",
                    "Escolha um cliente ou informe nome e WhatsApp, não os dois.",
                ));
            }
            (None, name, whatsapp) => CardCustomer::New {
                name: name.unwrap_or_default(),
                whatsapp: whatsapp.unwrap_or_default(),
                ownership: body.ownership.map(Into::into),
            },
        };
        Ok(Self {
            action_id: body.action_id,
            customer,
            stage_id: body.stage_id,
            intent: body.intent.map_or(LeadIntent::Buy, Into::into),
            source: body.source.map(Into::into),
            property_id: body.property_id,
            development_id: body.development_id,
            floor_plan_id: body.floor_plan_id,
            property_title: body.property_title,
            value_cents: body.value_cents,
        })
    }
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
pub struct DealPartyBody {
    contact_id: Uuid,
    role: PartyRoleDto,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Every field but version: omit to keep the saved value, null to clear it. assignee_ids and parties are whole lists; the first buyer, or else the first seller, is the main customer. property_id links a registered property and copies its title, use and type, and its price when the deal has no value; a field sent together wins over the copy. null takes the link away and keeps what was copied. development_id is the same for a development, with floor_plan_id for one of its floor plans, which may come later and leaves with development_id null; the price of the floor plan is copied only when the deal has no value and the price list is in force. A deal has a property or a development: send null in the other one to change. Outside the web, without property:read or while developments are turned off, development_id, floor_plan_id and unit_id are refused even when null, and nothing changes: leave them out. unit_id is one of the units of that floor plan: it leaves with the floor plan, its own price fills an empty value, its number is never copied, and it is refused while units are turned off"
)]
pub struct UpdateDealBody {
    pub version: i64,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<Uuid>)]
    property_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<Uuid>)]
    development_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<Uuid>)]
    floor_plan_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<Uuid>)]
    unit_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    property_title: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    development: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    floor_plan: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<PropertyUseDto>)]
    property_use: Option<Option<PropertyUseDto>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    property_type: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<i64>, minimum = 0)]
    value_cents: Option<Option<i64>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<FeeBody>)]
    fee: Option<Option<FeeBody>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>, max_length = 2000, example = "https://exemplo.com/contrato")]
    contract_url: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    description: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent_date")]
    #[schema(value_type = Option<Date>)]
    due_on: Option<Option<Date>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<Vec<Uuid>>, max_items = 20)]
    assignee_ids: Option<Option<Vec<Uuid>>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<Vec<DealPartyBody>>, min_items = 1, max_items = 60)]
    parties: Option<Option<Vec<DealPartyBody>>>,
}

impl TryFrom<UpdateDealBody> for DealChanges {
    type Error = UseCaseError;

    fn try_from(body: UpdateDealBody) -> Result<Self, Self::Error> {
        let fee = body
            .fee
            .map(|fee| fee.map(TryInto::try_into).transpose())
            .transpose()?;
        Ok(Self {
            property_id: body.property_id,
            development_id: body.development_id,
            floor_plan_id: body.floor_plan_id,
            unit_id: body.unit_id,
            property_title: body.property_title,
            development: body.development,
            floor_plan: body.floor_plan,
            property_use: body.property_use.map(|value| value.map(Into::into)),
            property_type: body.property_type,
            value_cents: body.value_cents,
            fee,
            contract_url: body.contract_url,
            description: body.description,
            due_on: body.due_on,
            assignee_ids: body.assignee_ids.map(Option::unwrap_or_default),
            parties: body.parties.map(|parties| {
                parties
                    .unwrap_or_default()
                    .into_iter()
                    .map(|party| DealParty {
                        contact_id: party.contact_id,
                        role: party.role.into(),
                    })
                    .collect()
            }),
        })
    }
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PlaceDto {
    First,
    Last,
    After,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "after_deal_id is the card right above, sent only when place is after; first and last count the whole stage"
)]
pub struct PlaceDealBody {
    version: i64,
    stage_id: Uuid,
    place: PlaceDto,
    after_deal_id: Option<Uuid>,
}

impl PlaceDealBody {
    pub fn into_request(self, id: Uuid) -> Result<PlaceDealRequest, UseCaseError> {
        let placement = match (self.place, self.after_deal_id) {
            (PlaceDto::First, None) => Placement::First,
            (PlaceDto::Last, None) => Placement::Last,
            (PlaceDto::After, Some(above)) => Placement::After(above),
            _ => {
                return Err(UseCaseError::validation(
                    "after_deal_id",
                    "Informe o cartão de cima só quando a posição depender dele.",
                ));
            }
        };
        Ok(PlaceDealRequest {
            id,
            version: self.version,
            stage_id: self.stage_id,
            placement,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::{date, time};

    use super::*;

    #[test]
    fn dates_and_times_travel_as_text_and_null_clears_a_date() {
        let next = NextActionDto {
            id: Uuid::nil(),
            action: "Ligar".into(),
            due_on: date!(2027 - 01 - 05),
            due_time: Some(time!(09:05)),
        };
        let next = serde_json::to_value(next).unwrap();
        assert_eq!(next["due_on"], "2027-01-05");
        assert_eq!(next["due_time"], "09:05");
        for (body, expected) in [
            (json!({ "version": 1 }), None),
            (json!({ "version": 1, "due_on": null }), Some(None)),
            (
                json!({ "version": 1, "due_on": "2027-01-05" }),
                Some(Some(date!(2027 - 01 - 05))),
            ),
        ] {
            let body: UpdateDealBody = serde_json::from_value(body).unwrap();
            assert!(body.due_on == expected);
        }
    }
}
