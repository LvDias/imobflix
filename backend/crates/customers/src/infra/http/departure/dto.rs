use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{DepartureProperty, HoldTakes};
use crate::application::usecases::departure::customer::{
    DepartureItem, GetDepartureCustomerResponse,
};
use crate::application::usecases::departure::customers::ListDepartureCustomersResponse;
use crate::application::usecases::departure::preview::{
    Amount, ContestableDeal, DealShown, HeldCustomer, HeldDeal, PreviewDepartureResponse,
    PropertiesAtDeparture, PropertiesShown,
};
use crate::application::usecases::departure::release::ReleaseHoldRequest;
use crate::infra::http::options::{
    ContestReasonDto, DataBlockDto, DepartureGroupDto, DocumentKindDto, HoldEndDto, HoldReasonDto,
    StayReasonDto, iso_date,
};

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DeparturePreviewQuery {
    /// Of someone else, for owner and admin. Without it, who asks.
    pub member_id: Option<Uuid>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListDepartureCustomersQuery {
    #[param(inline)]
    pub group: DepartureGroupDto,
    /// Part of the name.
    pub text: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub struct DeparturePreviewResponse {
    data: DeparturePreviewDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "version marks what was read: another one means that something changed. member and ownership_reviews only about someone else. hold_days is what this person accepted. documents_kept_until: the last day the documents of the customers that go now wait for this person to have an individual account. Null when they have one, while nothing erases them, and always about someone else. held_deals, held_customers and contestable_deals bring the first 100: held.deals, held_customers_total and contestable_total count all. agency_copy_days: for how many days, at least, the agency keeps its copy of a customer after they leave. A closed deal, an open request to erase and a file not checked outside keep it for longer, so the page says after how many days, never a date. Null: nothing erases it, so the page may not promise a term. is_delivery_paused: what leaves is not delivered to the individual account for now"
)]
struct DeparturePreviewDto {
    version: String,
    member: Option<DepartureMemberDto>,
    goes: DepartureAmountDto,
    held: DepartureAmountDto,
    stays: DepartureAmountDto,
    hold_days: Option<i64>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    held_until: Option<Date>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    documents_kept_until: Option<Date>,
    attended_by_colleagues: usize,
    removed_customers: usize,
    held_deals: Vec<HeldDealDto>,
    held_customers: Vec<HeldCustomerDto>,
    held_customers_total: usize,
    contestable_deals: Vec<ContestableDealDto>,
    contestable_total: usize,
    agency_copy_days: Option<i64>,
    is_delivery_paused: bool,
    /// Only when true: the referrals are on, and the page says when who referred a customer goes. It never says that one has a referral.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    has_referrals: bool,
    ownership_reviews: Option<DepartureReviewsDto>,
    properties: DeparturePropertiesDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Only the ones this person looks after. goes: of the broker, and nobody of the agency reads them any more. held: of the broker too, and they wait for a held customer. stays: of the agency, without anyone who looks after them. removed: of the broker, already removed: they do not go, and nobody can restore them after the departure. leaves_private_notes: one that goes or is held has internal notes, which stay in the agency"
)]
struct DeparturePropertiesDto {
    goes: DeparturePropertyListDto,
    held: DeparturePropertyListDto,
    stays: DeparturePropertyListDto,
    removed: usize,
    leaves_private_notes: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The first 100, the rented ones before: total counts all")]
struct DeparturePropertyListDto {
    data: Vec<DeparturePropertyDto>,
    total: usize,
}

#[derive(Serialize, ToSchema)]
struct DeparturePropertyDto {
    id: Uuid,
    code: String,
    title: String,
    city: String,
    has_rental_in_force: bool,
}

#[derive(Serialize, ToSchema)]
struct DepartureMemberDto {
    id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
struct DepartureReviewsDto {
    total: i64,
    repeated: i64,
}

#[derive(Serialize, ToSchema)]
struct DepartureAmountDto {
    customers: usize,
    deals: usize,
}

#[derive(Serialize, ToSchema)]
struct DepartureContactDto {
    id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "contact is null when the reader cannot see it, and is_seen is false when they cannot open the deal"
)]
struct HeldDealDto {
    id: Uuid,
    is_seen: bool,
    property_title: Option<String>,
    contact: Option<DepartureContactDto>,
    customer_is_mine: bool,
    reasons: Vec<HeldReasonDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "A held customer with other deals the reader opens: these leave the agency now too, and arrive with the customer. The first 100 customers and the first 20 deals of each"
)]
struct HeldCustomerDto {
    id: Uuid,
    name: String,
    other_deals: Vec<OtherDealDto>,
    other_deals_total: usize,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "ended_on and ended_as are null while the reason still holds")]
struct HeldReasonDto {
    reason: HoldReasonDto,
    #[serde(serialize_with = "iso_date::serialize")]
    #[schema(value_type = String, format = Date)]
    recorded_on: Date,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    ended_on: Option<Date>,
    ended_as: Option<HoldEndDto>,
}

#[derive(Serialize, ToSchema)]
struct OtherDealDto {
    id: Uuid,
    property_title: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct ContestableDealDto {
    id: Uuid,
    is_seen: bool,
    property_title: Option<String>,
    contact: Option<DepartureContactDto>,
    reason: ContestReasonDto,
    #[serde(serialize_with = "iso_date::serialize")]
    #[schema(value_type = String, format = Date)]
    happened_on: Date,
}

impl From<DepartureProperty> for DeparturePropertyDto {
    fn from(property: DepartureProperty) -> Self {
        Self {
            id: property.id,
            code: property.code,
            title: property.title,
            city: property.city,
            has_rental_in_force: property.has_rental_in_force,
        }
    }
}

impl From<PropertiesShown> for DeparturePropertyListDto {
    fn from(shown: PropertiesShown) -> Self {
        Self {
            data: shown.first.into_iter().map(Into::into).collect(),
            total: shown.total,
        }
    }
}

impl From<PropertiesAtDeparture> for DeparturePropertiesDto {
    fn from(properties: PropertiesAtDeparture) -> Self {
        Self {
            goes: properties.goes.into(),
            held: properties.held.into(),
            stays: properties.stays.into(),
            removed: properties.removed,
            leaves_private_notes: properties.leaves_private_notes,
        }
    }
}

impl From<Amount> for DepartureAmountDto {
    fn from(amount: Amount) -> Self {
        Self {
            customers: amount.customers,
            deals: amount.deals,
        }
    }
}

fn contact_of(deal: &DealShown) -> Option<DepartureContactDto> {
    let (id, name) = deal.contact.clone()?;
    Some(DepartureContactDto { id, name })
}

impl From<HeldDeal> for HeldDealDto {
    fn from(held: HeldDeal) -> Self {
        Self {
            id: held.deal.id,
            is_seen: held.deal.is_seen,
            contact: contact_of(&held.deal),
            property_title: held.deal.property_title,
            customer_is_mine: held.is_customer_mine,
            reasons: held
                .reasons
                .into_iter()
                .map(|reason| HeldReasonDto {
                    reason: reason.reason.into(),
                    recorded_on: reason.recorded_on,
                    ended_on: reason.ended.map(|(on, _)| on),
                    ended_as: reason.ended.map(|(_, how)| how.into()),
                })
                .collect(),
        }
    }
}

impl From<HeldCustomer> for HeldCustomerDto {
    fn from(held: HeldCustomer) -> Self {
        Self {
            id: held.id,
            name: held.name,
            other_deals: held
                .other_deals
                .into_iter()
                .map(|deal| OtherDealDto {
                    id: deal.id,
                    property_title: deal.property_title,
                })
                .collect(),
            other_deals_total: held.other_deals_total,
        }
    }
}

impl From<ContestableDeal> for ContestableDealDto {
    fn from(contestable: ContestableDeal) -> Self {
        Self {
            id: contestable.deal.id,
            is_seen: contestable.deal.is_seen,
            contact: contact_of(&contestable.deal),
            property_title: contestable.deal.property_title,
            reason: contestable.reason.into(),
            happened_on: contestable.happened_on,
        }
    }
}

impl From<PreviewDepartureResponse> for DeparturePreviewResponse {
    fn from(preview: PreviewDepartureResponse) -> Self {
        let about = preview.member;
        Self {
            data: DeparturePreviewDto {
                version: preview.version,
                ownership_reviews: about.as_ref().map(|member| DepartureReviewsDto {
                    total: member.reviews,
                    repeated: member.repeated_reviews,
                }),
                member: about.map(|member| DepartureMemberDto {
                    id: member.id,
                    name: member.name,
                }),
                goes: preview.goes.into(),
                held: preview.held.into(),
                stays: preview.stays.into(),
                hold_days: preview.hold_days,
                held_until: preview.held_until,
                documents_kept_until: preview.documents_kept_until,
                attended_by_colleagues: preview.attended_by_colleagues,
                removed_customers: preview.removed_customers,
                held_deals: preview.held_deals.into_iter().map(Into::into).collect(),
                held_customers: preview.held_customers.into_iter().map(Into::into).collect(),
                contestable_total: preview.contestable_total,
                agency_copy_days: preview.agency_copy_days,
                is_delivery_paused: preview.is_delivery_paused,
                has_referrals: preview.has_referrals,
                properties: preview.properties.into(),
                held_customers_total: preview.held_customers_total,
                contestable_deals: preview
                    .contestable_deals
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct DepartureCustomerListResponse {
    data: Vec<DepartureCustomerDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "closed_deals stay in the agency, and the person keeps these two facts. The first 20: closed_deals_total counts all"
)]
struct DepartureCustomerDto {
    id: Uuid,
    name: String,
    deals: usize,
    closed_deals: Vec<DepartureClosedDealDto>,
    closed_deals_total: usize,
}

#[derive(Serialize, ToSchema)]
struct DepartureClosedDealDto {
    property_title: Option<String>,
    #[serde(serialize_with = "iso_date::serialize")]
    #[schema(value_type = String, format = Date)]
    closed_on: Date,
}

impl From<ListDepartureCustomersResponse> for DepartureCustomerListResponse {
    fn from(response: ListDepartureCustomersResponse) -> Self {
        let data = response
            .data
            .into_iter()
            .map(|customer| DepartureCustomerDto {
                id: customer.id,
                name: customer.name,
                deals: customer.deals,
                closed_deals_total: customer.closed_deals_total,
                closed_deals: customer
                    .closed_deals
                    .into_iter()
                    .map(|(property_title, closed_on)| DepartureClosedDealDto {
                        property_title,
                        closed_on,
                    })
                    .collect(),
            })
            .collect();
        Self {
            data,
            meta: response.meta,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct DepartureCustomerResponse {
    data: DepartureCustomerDetailDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "has_mixed_deal: a deal the reader opens also has someone who is not their customer. agency_copy_days: as in the preview"
)]
struct DepartureCustomerDetailDto {
    goes: Vec<GoingItemDto>,
    stays: Vec<StayingItemDto>,
    has_mixed_deal: bool,
    agency_copy_days: Option<i64>,
    /// Only when true, as in the preview.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    has_referrals: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Either field or document. changed_on: the day the agency changed it. is_my_value: false when the value of today goes instead of the one this person recorded"
)]
struct GoingItemDto {
    field: Option<DataBlockDto>,
    document: Option<DepartureDocumentDto>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    changed_on: Option<Date>,
    is_my_value: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Either field or document")]
struct StayingItemDto {
    field: Option<DataBlockDto>,
    document: Option<DepartureDocumentDto>,
    reason: StayReasonDto,
}

#[derive(Serialize, ToSchema)]
struct DepartureDocumentDto {
    id: Uuid,
    name: String,
    kind: DocumentKindDto,
}

fn parts(item: DepartureItem) -> (Option<DataBlockDto>, Option<DepartureDocumentDto>) {
    match item {
        DepartureItem::Block(block) => (Some(block.into()), None),
        DepartureItem::File { id, name, kind } => {
            let kind = kind.into();
            (None, Some(DepartureDocumentDto { id, name, kind }))
        }
    }
}

impl From<GetDepartureCustomerResponse> for DepartureCustomerResponse {
    fn from(response: GetDepartureCustomerResponse) -> Self {
        let goes = response
            .goes
            .into_iter()
            .map(|going| {
                let (field, document) = parts(going.item);
                GoingItemDto {
                    field,
                    document,
                    changed_on: going.changed_on,
                    is_my_value: going.is_my_value,
                }
            })
            .collect();
        let stays = response
            .stays
            .into_iter()
            .map(|(item, reason)| {
                let (field, document) = parts(item);
                StayingItemDto {
                    field,
                    document,
                    reason: reason.into(),
                }
            })
            .collect();
        Self {
            data: DepartureCustomerDetailDto {
                goes,
                stays,
                has_mixed_deal: response.has_mixed_deal,
                agency_copy_days: response.agency_copy_days,
                has_referrals: response.has_referrals,
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ReleaseDealBody {
    version: i64,
    /// hold.customer_leaves of the page. Without it, when a customer does leave, 422 and nothing changes.
    confirms_customer_leaves: Option<bool>,
    /// hold.deal_leaves of the page. Without it, when the deal does leave, 422 and nothing changes.
    confirms_deal_leaves: Option<bool>,
    /// hold.property_leaves of the page. Without it, when a property does leave, 422 and nothing changes.
    confirms_property_leaves: Option<bool>,
}

impl ReleaseDealBody {
    pub fn into_request(self, deal_id: Uuid) -> ReleaseHoldRequest {
        ReleaseHoldRequest {
            deal_id,
            version: self.version,
            confirmed: HoldTakes {
                deal: self.confirms_deal_leaves.unwrap_or_default(),
                customer: self.confirms_customer_leaves.unwrap_or_default(),
                property: self.confirms_property_leaves.unwrap_or_default(),
            },
        }
    }
}
