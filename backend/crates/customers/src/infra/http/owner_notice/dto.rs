use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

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
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "about is null when the reader no longer sees the contact. actor_id is the member who did it, and null only for a request that was cancelled because it lost its sense. left_deal: the reader was taken out of the deal"
)]
struct OwnerNoticeDto {
    id: Uuid,
    kind: OwnerNoticeKindDto,
    actor_id: Option<Uuid>,
    left_deal: bool,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
    is_seen: bool,
    about: Option<NoticeAboutDto>,
}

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

impl From<OwnerNotice> for OwnerNoticeDto {
    fn from(notice: OwnerNotice) -> Self {
        Self {
            id: notice.id,
            kind: notice.kind.into(),
            actor_id: notice.actor_member_id,
            left_deal: notice.left_deal,
            occurred_at: notice.occurred_at,
            is_seen: notice.is_seen,
            about: notice.about.map(Into::into),
        }
    }
}

impl OwnerNoticeListResponse {
    pub fn new(notices: Vec<OwnerNotice>, meta: PageMeta) -> Self {
        Self {
            data: notices.into_iter().map(Into::into).collect(),
            meta,
        }
    }
}
