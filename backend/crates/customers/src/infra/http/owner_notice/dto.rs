use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::PropertyName;
use crate::application::repositories::traits::WaitingInDepartures;
use crate::application::usecases::owner_notice::list::ListOwnerNoticesResponse;
use crate::enterprise::entities::{NoticeAbout, OwnerNotice, PreviousContact};
use crate::infra::http::activity::DealLinkDto;
use crate::infra::http::options::OwnerNoticeKindDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListOwnerNoticesQuery {
    /// true: only the ones not seen yet.
    pub unseen: Option<bool>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Deserialize, ToSchema)]
pub struct MarkOwnerNoticesSeenBody {
    #[schema(max_items = 100)]
    pub ids: Vec<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub struct OwnerNoticeListResponse {
    data: Vec<OwnerNoticeDto>,
    meta: PageMeta,
    /// null: the reader may not answer them. Only owner and admin of an agency do, on the web channel.
    waiting_in_departures: Option<WaitingInDeparturesDto>,
}

/// What still waits for the agency in the departures of the whole account. Seeing the notices does not change it, and neither do unseen and the page.
#[derive(Serialize, ToSchema)]
struct WaitingInDeparturesDto {
    /// The ones of listBrokerRequests.
    customer_requests: u64,
    /// The ones in data of listErasuresToConfirm.
    erasures_to_confirm: u64,
    /// The sum of deals_to_answer of every row of listMemberDepartures.
    deals_to_answer: u64,
}

impl From<WaitingInDepartures> for WaitingInDeparturesDto {
    fn from(waiting: WaitingInDepartures) -> Self {
        Self {
            customer_requests: waiting.customer_requests,
            erasures_to_confirm: waiting.erasures_to_confirm,
            deals_to_answer: waiting.deals_to_answer,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "about is null when the reader no longer sees the contact. actor_id is the member who did it, and null only for a request that was cancelled because it lost its sense. left_deal: the reader was taken out of the deal. property only comes in property_edited and property_status_changed, whose about is always null. When the reader no longer sees the property it is null and the kind is always property_edited, so that nothing says what happened to it. occurred_at of a notice that joined several changes of the day is the one of the last"
)]
struct OwnerNoticeDto {
    id: Uuid,
    kind: OwnerNoticeKindDto,
    actor_id: Option<Uuid>,
    left_deal: bool,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
    is_seen: bool,
    /// Only in erasure_items: it waits in listErasuresToConfirm, and otherwise in listErasureRequests. false once confirmed.
    waits_in_departures: bool,
    about: Option<NoticeAboutDto>,
    property: Option<NoticePropertyDto>,
}

#[derive(Serialize, ToSchema)]
struct NoticePropertyDto {
    property_id: Uuid,
    code: String,
    title: String,
    /// It is only in the list of the removed ones: show it without a link.
    is_property_removed: bool,
    /// What changed, never the value, in this order. Empty in property_status_changed.
    sections: Vec<NoticeSectionDto>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum NoticeSectionDto {
    Data,
    Price,
    RegistryNumber,
    Photos,
    Files,
    Authorization,
    Rental,
}

/// In the order of the page.
const SECTIONS: [(&str, NoticeSectionDto); 7] = [
    ("data", NoticeSectionDto::Data),
    ("price", NoticeSectionDto::Price),
    ("registry_number", NoticeSectionDto::RegistryNumber),
    ("photos", NoticeSectionDto::Photos),
    ("files", NoticeSectionDto::Files),
    ("authorization", NoticeSectionDto::Authorization),
    ("rental", NoticeSectionDto::Rental),
];

#[derive(Serialize, ToSchema)]
#[schema(
    description = "deal is null when the reader does not see it, and then fields is empty. fields has the names the audit uses. previous has what was replaced, until the customer goes to the agency or is anonymized"
)]
struct NoticeAboutDto {
    contact_id: Uuid,
    contact_name: String,
    /// The customer has no page anymore: show the name without a link.
    is_contact_removed: bool,
    deal: Option<DealLinkDto>,
    fields: Vec<String>,
    previous: Option<PreviousContactDto>,
}

#[derive(Serialize, ToSchema)]
struct PreviousContactDto {
    name: Option<String>,
    whatsapp: Option<String>,
    email: Option<String>,
}

impl From<PreviousContact> for PreviousContactDto {
    fn from(previous: PreviousContact) -> Self {
        Self {
            name: previous.name,
            whatsapp: previous.whatsapp,
            email: previous.email,
        }
    }
}

impl From<NoticeAbout> for NoticeAboutDto {
    fn from(about: NoticeAbout) -> Self {
        Self {
            contact_id: about.contact_id,
            contact_name: about.contact_name,
            is_contact_removed: about.is_contact_removed,
            deal: about
                .deal
                .map(|(id, property_title)| DealLinkDto { id, property_title }),
            fields: about.fields,
            previous: about.previous.map(Into::into),
        }
    }
}

impl From<(OwnerNotice, Option<PropertyName>)> for OwnerNoticeDto {
    fn from((notice, property): (OwnerNotice, Option<PropertyName>)) -> Self {
        let property = notice
            .property
            .zip(property)
            .map(|((property_id, sections), named)| NoticePropertyDto {
                property_id,
                code: named.code,
                title: named.title,
                is_property_removed: named.is_removed,
                sections: SECTIONS
                    .into_iter()
                    .filter(|(name, _)| sections.iter().any(|section| section == name))
                    .map(|(_, section)| section)
                    .collect(),
            });
        Self {
            id: notice.id,
            kind: notice.kind.into(),
            actor_id: notice.actor_member_id,
            left_deal: notice.left_deal,
            occurred_at: notice.occurred_at,
            is_seen: notice.is_seen,
            waits_in_departures: notice.waits_in_departures,
            about: notice.about.map(Into::into),
            property,
        }
    }
}

impl From<ListOwnerNoticesResponse> for OwnerNoticeListResponse {
    fn from(listed: ListOwnerNoticesResponse) -> Self {
        Self {
            data: listed.data.into_iter().map(Into::into).collect(),
            meta: listed.meta,
            waiting_in_departures: listed.waiting_in_departures.map(Into::into),
        }
    }
}
