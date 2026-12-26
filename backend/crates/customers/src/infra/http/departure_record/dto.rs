use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError, clock};
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{
    ArrivedAs, Contest, DepartedProperty, RecordedCommission, SettledDeal, SettledHold,
};
use crate::application::usecases::departure::record::{
    DepartureView, GetDepartureResponse, ListDeparturesResponse,
};
use crate::enterprise::value_objects::Fee;
use crate::infra::http::deal::dto::FeeBody;
use crate::infra::http::options::{
    CommissionAnswerDto, ContestAnswerDto, ContestReasonDto, HoldReasonDto, HoldStateDto, iso_date,
};

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListDeparturesQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub struct MyDepartureListResponse {
    data: Vec<MyDepartureDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub struct MyDepartureResponse {
    data: MyDepartureDto,
    /// The held ones first. At most 500.
    deals: Vec<SettledDealDto>,
    /// Of the broker, by code.
    properties: Vec<MyDepartedPropertyDto>,
}

#[derive(Serialize, ToSchema)]
struct ArrivedAsDto {
    property_id: Uuid,
    #[schema(example = "IM-0007")]
    code: String,
}

impl From<ArrivedAs> for ArrivedAsDto {
    fn from(there: ArrivedAs) -> Self {
        Self {
            property_id: there.property_id,
            code: there.code,
        }
    }
}

/// Apart from the one of the agency, so that what is said here of a copy never reaches it.
#[derive(Serialize, ToSchema)]
struct MyDepartedPropertyDto {
    code: String,
    /// False while it waits for a held customer.
    has_left: bool,
    /// In the individual account of this person. Null also for one that will never arrive, without saying so.
    #[schema(required = true)]
    arrived_as: Option<ArrivedAsDto>,
}

impl From<DepartedProperty> for MyDepartedPropertyDto {
    fn from(property: DepartedProperty) -> Self {
        Self {
            code: property.code,
            has_left: property.has_left,
            arrived_as: property.arrived_as.map(Into::into),
        }
    }
}

/// For the agency.
#[derive(Serialize, ToSchema)]
struct DepartedPropertyDto {
    code: String,
    /// False while it waits for a held customer.
    has_left: bool,
}

impl From<DepartedProperty> for DepartedPropertyDto {
    fn from(property: DepartedProperty) -> Self {
        Self {
            code: property.code,
            has_left: property.has_left,
        }
    }
}

/// For the person who left.
#[derive(Serialize, ToSchema)]
struct MyDepartureDto {
    id: Uuid,
    agency_name: Option<String>,
    #[serde(with = "iso_date")]
    left_on: Date,
    /// The agency ended the membership, and not the person.
    was_removed: bool,
    /// The days of the rule this person accepted.
    hold_days: Option<i16>,
    held_deals: i64,
    commissions_to_answer: i64,
    without_commission: i64,
    /// Requests of customers that this person has not answered.
    open_requests: i64,
    /// The nearest last day to answer one that erases: after it, without an answer, the data is erased. Null when no term runs.
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    requests_until: Option<Date>,
    /// They left the agency, and are not in the individual account.
    customers_waiting: i64,
    customers_arrived: i64,
    /// Of the broker, the ones that wait for a held customer included. It never changes.
    properties_total: i64,
    properties_arrived: i64,
    /// There is an individual account, and a customer or a property that was ready is still not there after a day.
    is_late: bool,
    /// Nothing is copied nor arrives for now, in any departure. While true, `is_late` does not mean that it is tried again.
    is_delivery_paused: bool,
    /// The nearest day until which the documents of a customer wait for an individual account. Null when no term runs. It is never of a property.
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    documents_until: Option<Date>,
    /// The customers with exactly this day.
    documents_until_customers: usize,
    /// The customers that still wait and will arrive without their documents: the term ended before there was an individual account.
    documents_erased_customers: i64,
}

#[derive(Serialize, ToSchema)]
pub struct MemberDepartureListResponse {
    data: Vec<MemberDepartureDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub struct MemberDepartureResponse {
    data: MemberDepartureDto,
    /// The ones that wait for the agency first, then the held ones. At most 500.
    deals: Vec<SettledDealDto>,
    /// Of the broker, by code. Nothing else is said of them.
    properties: Vec<DepartedPropertyDto>,
}

/// For owner and admin of the agency.
#[derive(Serialize, ToSchema)]
struct MemberDepartureDto {
    id: Uuid,
    member_name: Option<String>,
    #[serde(with = "iso_date")]
    left_on: Date,
    /// Who removed them. Null when they left by themselves.
    ended_by_name: Option<String>,
    was_removed: bool,
    hold_days: Option<i16>,
    held_deals: i64,
    contests_to_answer: i64,
    without_commission: i64,
    /// Deals with a contest without an answer (of a hold that still runs, or that asks for a commission), or without a hold that runs and with no commission recorded, or one the broker disagreed with. Each deal once.
    deals_to_answer: i64,
}

#[derive(Serialize, ToSchema)]
struct SettledDealDto {
    deal_id: Uuid,
    /// Whether the person could open the deal on the day they left. When false, their page has no property.
    is_seen: bool,
    property_title: Option<String>,
    /// For the person, the first name and the last initial, and only of the customer they brought. For the agency, null after the deal left, and in an open deal after the customer left.
    customer_name: Option<String>,
    has_left: bool,
    /// Only for the agency.
    #[serde(skip_serializing_if = "Option::is_none")]
    in_agency: Option<DealInAgencyDto>,
    hold: Option<SettledHoldDto>,
    /// In progress at the departure: the agency records a commission, or it reads as not agreed yet.
    takes_commission: bool,
    commission: Option<RecordedCommissionDto>,
    /// Someone else ended it in the 30 days before the departure: the person may ask for a commission.
    contestable: Option<ContestableDto>,
    contest: Option<ContestDto>,
}

#[derive(Serialize, ToSchema)]
struct DealInAgencyDto {
    /// Link to the deal only when true.
    can_open: bool,
    has_assignee: bool,
    /// Whether it is one of deals_to_answer.
    waits_for_agency: bool,
}

#[derive(Serialize, ToSchema)]
struct SettledHoldDto {
    reasons: Vec<HoldReasonDto>,
    #[serde(with = "iso_date")]
    until: Date,
    /// ended: it was of the agency and stayed. How is not said.
    state: HoldStateDto,
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    ended_on: Option<Date>,
}

/// Only the one that was typed.
#[derive(Serialize, ToSchema)]
struct CommissionValueDto {
    amount_cents: Option<i64>,
    #[schema(example = "2.6000")]
    percentage: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct RecordedCommissionDto {
    id: Uuid,
    value: CommissionValueDto,
    #[serde(with = "iso_date")]
    recorded_on: Date,
    /// Null while the person did not answer.
    answer: Option<CommissionAnswerDto>,
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    answered_on: Option<Date>,
}

#[derive(Serialize, ToSchema)]
struct ContestableDto {
    reason: ContestReasonDto,
    #[serde(with = "iso_date")]
    on: Date,
}

#[derive(Serialize, ToSchema)]
struct ContestDto {
    /// Null when the data of someone of the deal was erased.
    reason: Option<String>,
    /// The commission the person asks. Null in the contest of a hold.
    asked: Option<CommissionValueDto>,
    #[serde(with = "iso_date")]
    contested_on: Date,
    answer: Option<ContestAnswerDto>,
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    answered_on: Option<Date>,
}

impl From<Fee> for CommissionValueDto {
    fn from(value: Fee) -> Self {
        let (amount_cents, percentage) = match value {
            Fee::Amount(cents) => (Some(cents), None),
            Fee::Percentage(percentage) => (None, Some(percentage.to_string())),
        };
        Self {
            amount_cents,
            percentage,
        }
    }
}

impl From<SettledHold> for SettledHoldDto {
    fn from(hold: SettledHold) -> Self {
        Self {
            reasons: hold.reasons.into_iter().map(Into::into).collect(),
            until: hold.until,
            state: hold.state.into(),
            ended_on: hold.ended_on,
        }
    }
}

impl From<RecordedCommission> for RecordedCommissionDto {
    fn from(commission: RecordedCommission) -> Self {
        let (answer, answered_on) = commission.answer.unzip();
        Self {
            id: commission.id,
            value: commission.value.into(),
            recorded_on: commission.recorded_on,
            answer: answer.map(Into::into),
            answered_on,
        }
    }
}

impl From<Contest> for ContestDto {
    fn from(contest: Contest) -> Self {
        let (answer, answered_on) = contest.answer.unzip();
        Self {
            reason: contest.reason,
            asked: contest.asked.map(Into::into),
            contested_on: contest.contested_on,
            answer: answer.map(Into::into),
            answered_on,
        }
    }
}

impl SettledDealDto {
    fn new(deal: SettledDeal, is_agency: bool) -> Self {
        Self {
            deal_id: deal.deal_id,
            is_seen: deal.is_seen,
            property_title: deal.property_title,
            customer_name: deal.customer_name,
            has_left: deal.has_left,
            in_agency: is_agency.then_some(DealInAgencyDto {
                can_open: deal.can_open,
                has_assignee: deal.has_assignee,
                waits_for_agency: deal.waits_for_agency,
            }),
            hold: deal.hold.map(Into::into),
            takes_commission: deal.takes_commission,
            commission: deal.commission.map(Into::into),
            contestable: deal.contestable.map(|(reason, on)| ContestableDto {
                reason: reason.into(),
                on,
            }),
            contest: deal.contest.map(Into::into),
        }
    }
}

impl From<DepartureView> for MyDepartureDto {
    fn from(view: DepartureView) -> Self {
        let summary = view.summary;
        let (progress, is_late, documents_until) = match view.arrival {
            Some(arrival) => (arrival.progress, arrival.is_late, arrival.documents_until),
            None => Default::default(),
        };
        Self {
            id: summary.id,
            agency_name: view.name,
            left_on: clock::business_date(summary.left_at),
            was_removed: summary.ended_by_member_id.is_some(),
            hold_days: summary.hold_days,
            held_deals: summary.held_deals,
            commissions_to_answer: summary.commissions_to_answer,
            without_commission: summary.without_commission,
            open_requests: summary.open_requests,
            requests_until: summary.requests_until,
            customers_waiting: progress.customers_waiting,
            customers_arrived: progress.customers_arrived,
            properties_total: progress.properties.total,
            properties_arrived: progress.properties.arrived,
            is_late,
            is_delivery_paused: view.is_delivery_paused,
            documents_until: documents_until.map(|(day, _)| day),
            documents_until_customers: documents_until.map_or(0, |(_, customers)| customers),
            documents_erased_customers: progress.customers_without_documents,
        }
    }
}

impl From<DepartureView> for MemberDepartureDto {
    fn from(view: DepartureView) -> Self {
        let summary = view.summary;
        Self {
            id: summary.id,
            member_name: view.name,
            left_on: clock::business_date(summary.left_at),
            ended_by_name: view.ended_by,
            was_removed: summary.ended_by_member_id.is_some(),
            hold_days: summary.hold_days,
            held_deals: summary.held_deals,
            contests_to_answer: summary.contests_to_answer,
            without_commission: summary.without_commission,
            deals_to_answer: summary.deals_to_answer,
        }
    }
}

impl From<ListDeparturesResponse> for MyDepartureListResponse {
    fn from(response: ListDeparturesResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        }
    }
}

impl From<ListDeparturesResponse> for MemberDepartureListResponse {
    fn from(response: ListDeparturesResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        }
    }
}

fn shown(deals: Vec<SettledDeal>, is_agency: bool) -> Vec<SettledDealDto> {
    let deals = deals.into_iter();
    deals
        .map(|deal| SettledDealDto::new(deal, is_agency))
        .collect()
}

impl From<GetDepartureResponse> for MyDepartureResponse {
    fn from(response: GetDepartureResponse) -> Self {
        Self {
            data: response.departure.into(),
            deals: shown(response.deals, false),
            properties: response.properties.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<GetDepartureResponse> for MemberDepartureResponse {
    fn from(response: GetDepartureResponse) -> Self {
        Self {
            data: response.departure.into(),
            deals: shown(response.deals, true),
            properties: response.properties.into_iter().map(Into::into).collect(),
        }
    }
}

/// The message of the fee of a deal speaks of the value of the sale, which is not here.
fn commission(body: FeeBody) -> Result<Fee, UseCaseError> {
    Fee::try_from(body).map_err(|_| {
        UseCaseError::validation(
            "commission",
            "Use uma porcentagem de até 100, com no máximo 4 casas decimais, como 2,6.",
        )
    })
}

#[derive(Deserialize, ToSchema)]
pub struct RecordCommissionBody {
    commission: FeeBody,
    /// The one the page showed, null when there was none.
    #[schema(required = true)]
    replaces_id: Option<Uuid>,
}

impl RecordCommissionBody {
    pub fn into_parts(self) -> Result<(Fee, Option<Uuid>), UseCaseError> {
        Ok((commission(self.commission)?, self.replaces_id))
    }
}

#[derive(Deserialize, ToSchema)]
pub struct AnswerCommissionBody {
    /// The one the page showed: another may have been recorded since.
    pub commission_id: Uuid,
    pub answer: CommissionAnswerDto,
}

#[derive(Deserialize, ToSchema)]
pub struct ContestSettlementBody {
    #[schema(min_length = 1, max_length = 500)]
    reason: String,
    /// Required for a contestable deal, and refused for a held one.
    commission: Option<FeeBody>,
}

impl ContestSettlementBody {
    pub fn into_parts(self) -> Result<(String, Option<Fee>), UseCaseError> {
        Ok((self.reason, self.commission.map(commission).transpose()?))
    }
}

#[derive(Deserialize, ToSchema)]
pub struct AnswerContestBody {
    /// kept: the hold goes on, and only for a deal still held; releasing it is its own route. accepted and refused: only for the commission asked for a contestable deal.
    pub answer: ContestAnswerDto,
}
