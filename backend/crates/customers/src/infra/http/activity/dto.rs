use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::TimelineFilter;
use crate::application::usecases::activity::list_timeline::{ListTimelineRequest, TimelineEntry};
use crate::application::usecases::activity::register::RegisterActivityRequest;
use crate::enterprise::entities::{Activity, ActivityContent, ActivityTarget, HistoryChange};
use crate::infra::http::options::{
    LossReasonDto, OwnershipDto, PartyRoleDto, RecordKindDto, RequestStatusDto,
};

const REMOVED_PERSON: &str = "Pessoa removida";

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum TimelineEntryTypeDto {
    Record,
    History,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TimelineQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    #[param(inline)]
    r#type: Option<TimelineEntryTypeDto>,
}

impl TimelineQuery {
    pub fn about(self, target: ActivityTarget) -> Result<ListTimelineRequest, UseCaseError> {
        Ok(ListTimelineRequest {
            target,
            filter: self.r#type.map(|entry_type| match entry_type {
                TimelineEntryTypeDto::Record => TimelineFilter::Records,
                TimelineEntryTypeDto::History => TimelineFilter::History,
            }),
            page: PageRequest::new(self.page, self.per_page)?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Exactly one of contact_id and deal_id. A comment on the card is a note on the deal. action_id is made by the client once per form and repeated until an answer arrives: a repetition by the same person answers the first record, whatever the other fields, and 404 when it was removed meanwhile. The code of somebody else of the workspace is 404. Without it, every request registers another one"
)]
pub struct RegisterActivityBody {
    action_id: Option<Uuid>,
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
    kind: RecordKindDto,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
    #[schema(max_length = 2000)]
    text: Option<String>,
    #[schema(minimum = 0)]
    amount_cents: Option<i64>,
}

impl TryFrom<RegisterActivityBody> for RegisterActivityRequest {
    type Error = UseCaseError;

    fn try_from(body: RegisterActivityBody) -> Result<Self, Self::Error> {
        let target = match (body.contact_id, body.deal_id) {
            (Some(id), None) => ActivityTarget::Contact(id),
            (None, Some(id)) => ActivityTarget::Deal(id),
            (None, None) => {
                return Err(UseCaseError::validation(
                    "contact_id",
                    "Escolha um cliente ou um negócio.",
                ));
            }
            (Some(_), Some(_)) => {
                return Err(UseCaseError::validation(
                    "deal_id",
                    "Escolha só um: o cliente ou o negócio.",
                ));
            }
        };
        Ok(Self {
            action_id: body.action_id,
            target,
            kind: body.kind.into(),
            occurred_at: body.occurred_at,
            text: body.text,
            amount_cents: body.amount_cents,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "The whole record: an omitted text or amount_cents is erased")]
pub struct UpdateActivityBody {
    pub version: i64,
    pub kind: RecordKindDto,
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    #[schema(max_length = 2000)]
    pub text: Option<String>,
    #[schema(minimum = 0)]
    pub amount_cents: Option<i64>,
}

#[derive(Serialize, ToSchema)]
struct ActivityDto {
    id: Uuid,
    version: i64,
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
    kind: RecordKindDto,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
    text: Option<String>,
    amount_cents: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct ActivityResponse {
    data: ActivityDto,
}

impl TryFrom<Activity> for ActivityResponse {
    type Error = UseCaseError;

    fn try_from(activity: Activity) -> Result<Self, Self::Error> {
        let data = activity.data().clone();
        let ActivityContent::Record {
            target,
            kind,
            text,
            amount_cents,
        } = data.content
        else {
            return Err(UseCaseError::Internal("activity is not a record".into()));
        };
        let (contact_id, deal_id) = match target {
            ActivityTarget::Contact(id) => (Some(id), None),
            ActivityTarget::Deal(id) => (None, Some(id)),
        };
        Ok(Self {
            data: ActivityDto {
                id: activity.id(),
                version: activity.version(),
                contact_id,
                deal_id,
                kind: kind.into(),
                occurred_at: data.occurred_at,
                text,
                amount_cents,
            },
        })
    }
}

#[derive(Serialize, ToSchema)]
pub struct DealLinkDto {
    pub id: Uuid,
    pub property_title: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TimelineChangeDto {
    DealCreated,
    StageChanged {
        from: String,
        to: String,
    },
    ValueChanged {
        #[schema(required)]
        from: Option<i64>,
        #[schema(required)]
        to: Option<i64>,
    },
    AssigneeAdded {
        name: String,
    },
    AssigneeRemoved {
        name: String,
    },
    PartyAdded {
        name: String,
        role: PartyRoleDto,
    },
    PartyRemoved {
        name: String,
        role: PartyRoleDto,
    },
    PartyRoleChanged {
        name: String,
        from: PartyRoleDto,
        to: PartyRoleDto,
    },
    DealClosed,
    DealLost {
        reason: Option<LossReasonDto>,
        text: Option<String>,
    },
    DealReopened {
        reason: Option<String>,
    },
    OwnershipRequested {
        to: OwnershipDto,
    },
    OwnershipAnswered {
        to: OwnershipDto,
        status: RequestStatusDto,
    },
    /// Only of a customer that a broker brought, when another person did it. The names of the audit, no value.
    ContactEdited {
        fields: Vec<String>,
    },
    ContactMerged,
    ContactAssigned,
    /// What has no line of its own in the history.
    DealEdited {
        fields: Vec<String>,
    },
    /// Neither who referred nor the reason.
    ReferralChanged,
    ReferralRemoved,
}

#[derive(Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
enum TimelineContentDto {
    Record {
        version: i64,
        kind: RecordKindDto,
        text: Option<String>,
        amount_cents: Option<i64>,
        can_edit: bool,
    },
    History {
        change: TimelineChangeDto,
    },
    SiteForm {
        form_name: String,
        text: Option<String>,
    },
}

impl TimelineContentDto {
    fn history(change: HistoryChange, name: String) -> Self {
        let change = match change {
            HistoryChange::DealCreated => TimelineChangeDto::DealCreated,
            HistoryChange::StageChanged { from, to, .. } => {
                TimelineChangeDto::StageChanged { from, to }
            }
            HistoryChange::ValueChanged { from, to } => {
                TimelineChangeDto::ValueChanged { from, to }
            }
            HistoryChange::AssigneeAdded { .. } => TimelineChangeDto::AssigneeAdded { name },
            HistoryChange::AssigneeRemoved { .. } => TimelineChangeDto::AssigneeRemoved { name },
            HistoryChange::PartyAdded { role, .. } => TimelineChangeDto::PartyAdded {
                name,
                role: role.into(),
            },
            HistoryChange::PartyRemoved { role, .. } => TimelineChangeDto::PartyRemoved {
                name,
                role: role.into(),
            },
            HistoryChange::PartyRoleChanged { from, to, .. } => {
                TimelineChangeDto::PartyRoleChanged {
                    name,
                    from: from.into(),
                    to: to.into(),
                }
            }
            HistoryChange::DealClosed { .. } => TimelineChangeDto::DealClosed,
            HistoryChange::DealLost { reason, text } => TimelineChangeDto::DealLost {
                reason: reason.map(Into::into),
                text,
            },
            HistoryChange::DealReopened { reason } => TimelineChangeDto::DealReopened { reason },
            HistoryChange::OwnershipRequested { to, .. } => {
                TimelineChangeDto::OwnershipRequested { to: to.into() }
            }
            HistoryChange::OwnershipAnswered { to, status, .. } => {
                TimelineChangeDto::OwnershipAnswered {
                    to: to.into(),
                    status: status.into(),
                }
            }
            HistoryChange::ContactEdited { fields, .. } => {
                TimelineChangeDto::ContactEdited { fields }
            }
            HistoryChange::ContactMerged { .. } => TimelineChangeDto::ContactMerged,
            HistoryChange::ContactAssigned { .. } => TimelineChangeDto::ContactAssigned,
            HistoryChange::DealEdited { fields } => TimelineChangeDto::DealEdited { fields },
            HistoryChange::ReferralChanged { .. } => TimelineChangeDto::ReferralChanged,
            HistoryChange::ReferralRemoved { .. } => TimelineChangeDto::ReferralRemoved,
            HistoryChange::SiteForm {
                form_name, message, ..
            } => {
                return Self::SiteForm {
                    form_name,
                    text: message,
                };
            }
        };
        Self::History { change }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "author is null when the system did it")]
struct TimelineEntryDto {
    id: Uuid,
    author: Option<String>,
    deal: Option<DealLinkDto>,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
    #[serde(flatten)]
    content: TimelineContentDto,
}

impl From<TimelineEntry> for TimelineEntryDto {
    fn from(entry: TimelineEntry) -> Self {
        let activity = entry.item.activity;
        let data = activity.data().clone();
        let content = match data.content {
            ActivityContent::Record {
                kind,
                text,
                amount_cents,
                ..
            } => TimelineContentDto::Record {
                version: activity.version(),
                kind: kind.into(),
                text,
                amount_cents,
                can_edit: entry.can_edit,
            },
            ActivityContent::History { change, .. } => {
                let name = entry.assignee.or(entry.item.contact_name);
                TimelineContentDto::history(change, name.unwrap_or_else(|| REMOVED_PERSON.into()))
            }
        };
        Self {
            id: activity.id(),
            author: entry.author,
            deal: activity.deal_id().map(|id| DealLinkDto {
                id,
                property_title: entry.item.property_title,
            }),
            occurred_at: data.occurred_at,
            content,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct TimelineResponse {
    data: Vec<TimelineEntryDto>,
    meta: PageMeta,
}

impl TimelineResponse {
    pub fn new(entries: Vec<TimelineEntry>, meta: PageMeta) -> Self {
        Self {
            data: entries.into_iter().map(Into::into).collect(),
            meta,
        }
    }
}
