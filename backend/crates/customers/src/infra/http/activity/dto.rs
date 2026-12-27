use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::TimelineFilter;
use crate::application::usecases::activity::answer::AnswerProposalRequest;
use crate::application::usecases::activity::list_timeline::{ListTimelineRequest, TimelineEntry};
use crate::application::usecases::activity::register::{NewProposal, RegisterActivityRequest};
use crate::application::usecases::activity::update::UpdateActivityRequest;
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityTarget, HistoryChange, Proposal,
};
use crate::enterprise::value_objects::ProposalStatus;
use crate::infra::http::options::{
    LossReasonDto, OwnershipDto, PartyRoleDto, ProposalSideDto, RecordKindDto, RequestStatusDto,
    iso_date,
};

const REMOVED_PERSON: &str = "Pessoa removida";

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum TimelineEntryTypeDto {
    Record,
    History,
    Proposal,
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
    pub fn asks_for_proposals(&self) -> bool {
        matches!(self.r#type, Some(TimelineEntryTypeDto::Proposal))
    }

    pub fn about(self, target: ActivityTarget) -> Result<ListTimelineRequest, UseCaseError> {
        Ok(ListTimelineRequest {
            target,
            filter: self.r#type.map(|entry_type| match entry_type {
                TimelineEntryTypeDto::Record => TimelineFilter::Records,
                TimelineEntryTypeDto::History => TimelineFilter::History,
                TimelineEntryTypeDto::Proposal => TimelineFilter::Proposals,
            }),
            page: PageRequest::new(self.page, self.per_page)?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
struct AnsweredProposalBody {
    id: Uuid,
    version: i64,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Gives a state to a proposal of a deal, which starts open and needs amount_cents; the conditions go in text. valid_until is the last day of the deadline, in São Paulo. answers is the open proposal of the other side, in the same deal, that this counter-offer answers: both are saved or none. 422 on proposal while proposals are turned off"
)]
struct NewProposalBody {
    made_by: ProposalSideDto,
    #[serde(default, with = "iso_date::option")]
    valid_until: Option<Date>,
    answers: Option<AnsweredProposalBody>,
}

impl From<NewProposalBody> for NewProposal {
    fn from(body: NewProposalBody) -> Self {
        Self {
            made_by: body.made_by.into(),
            valid_until: body.valid_until,
            answers: body.answers.map(|answered| (answered.id, answered.version)),
        }
    }
}

#[derive(Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ProposalStatusDto {
    Open,
    Expired,
    Accepted,
    Refused,
    Withdrawn,
    Countered,
}

impl From<ProposalStatus> for ProposalStatusDto {
    fn from(status: ProposalStatus) -> Self {
        match status {
            ProposalStatus::Open => Self::Open,
            ProposalStatus::Accepted => Self::Accepted,
            ProposalStatus::Refused => Self::Refused,
            ProposalStatus::Withdrawn => Self::Withdrawn,
            ProposalStatus::Countered => Self::Countered,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "status is expired when it is open and the last day of the deadline, in São Paulo, has passed: nothing is written then. answers_id is the proposal that this counter-offer answers, which may have been removed"
)]
pub struct ProposalDto {
    made_by: ProposalSideDto,
    #[serde(serialize_with = "iso_date::option::serialize")]
    valid_until: Option<Date>,
    status: ProposalStatusDto,
    answers_id: Option<Uuid>,
}

impl From<Proposal> for ProposalDto {
    fn from(proposal: Proposal) -> Self {
        let is_expired = proposal.is_expired(clock::business_date(clock::now()));
        Self {
            made_by: proposal.made_by.into(),
            valid_until: proposal.valid_until,
            status: if is_expired {
                ProposalStatusDto::Expired
            } else {
                proposal.status.into()
            },
            answers_id: proposal.answers_id,
        }
    }
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ProposalAnswerDto {
    Accepted,
    Refused,
    Withdrawn,
    Open,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "open undoes the answer that the proposal has. action_id is made by the client once per answer and repeated until a reply arrives: a repetition by the same person answers the proposal as it is now and writes nothing"
)]
pub struct AnswerProposalBody {
    action_id: Uuid,
    version: i64,
    status: ProposalAnswerDto,
}

impl AnswerProposalBody {
    pub fn into_request(self, id: Uuid) -> AnswerProposalRequest {
        AnswerProposalRequest {
            id,
            version: self.version,
            action_id: self.action_id,
            status: match self.status {
                ProposalAnswerDto::Accepted => ProposalStatus::Accepted,
                ProposalAnswerDto::Refused => ProposalStatus::Refused,
                ProposalAnswerDto::Withdrawn => ProposalStatus::Withdrawn,
                ProposalAnswerDto::Open => ProposalStatus::Open,
            },
        }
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
    proposal: Option<NewProposalBody>,
}

impl RegisterActivityBody {
    pub fn has_proposal(&self) -> bool {
        self.proposal.is_some()
    }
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
            proposal: body.proposal.map(Into::into),
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Only of a proposal with a state. A null or omitted valid_until takes the deadline away"
)]
struct ProposalChangeBody {
    #[serde(default, with = "iso_date::option")]
    valid_until: Option<Date>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole record: an omitted text or amount_cents is erased, and an omitted proposal keeps the deadline. 409 refused, with the message to show, when the proposal has an answer or would stop being one"
)]
pub struct UpdateActivityBody {
    version: i64,
    kind: RecordKindDto,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
    #[schema(max_length = 2000)]
    text: Option<String>,
    #[schema(minimum = 0)]
    amount_cents: Option<i64>,
    proposal: Option<ProposalChangeBody>,
}

impl UpdateActivityBody {
    pub fn has_proposal(&self) -> bool {
        self.proposal.is_some()
    }

    pub fn into_request(self, id: Uuid) -> UpdateActivityRequest {
        UpdateActivityRequest {
            id,
            version: self.version,
            kind: self.kind.into(),
            occurred_at: self.occurred_at,
            text: self.text,
            amount_cents: self.amount_cents,
            valid_until: self.proposal.map(|proposal| proposal.valid_until),
        }
    }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    proposal: Option<ProposalDto>,
}

#[derive(Serialize, ToSchema)]
pub struct ActivityResponse {
    data: ActivityDto,
}

impl ActivityResponse {
    pub fn new(activity: Activity, shows_proposals: bool) -> Result<Self, UseCaseError> {
        let data = activity.data().clone();
        let ActivityContent::Record {
            target,
            kind,
            text,
            amount_cents,
            proposal,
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
                proposal: proposal.filter(|_| shows_proposals).map(Into::into),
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
    /// open when the answer was undone. Null, with the amount, when a broker who left answered the proposal of a colleague.
    ProposalAnswered {
        #[schema(value_type = Option<ProposalAnswerDto>)]
        status: Option<ProposalStatusDto>,
        amount_cents: Option<i64>,
    },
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
        #[serde(skip_serializing_if = "Option::is_none")]
        proposal: Option<ProposalDto>,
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
            HistoryChange::ProposalAnswered {
                status,
                amount_cents,
                ..
            } => TimelineChangeDto::ProposalAnswered {
                status: status.map(Into::into),
                amount_cents,
            },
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

impl TimelineEntryDto {
    fn new(entry: TimelineEntry, shows_proposals: bool) -> Self {
        let activity = entry.item.activity;
        let data = activity.data().clone();
        let content = match data.content {
            ActivityContent::Record {
                kind,
                text,
                amount_cents,
                proposal,
                ..
            } => TimelineContentDto::Record {
                version: activity.version(),
                kind: kind.into(),
                text,
                amount_cents,
                can_edit: entry.can_edit,
                proposal: proposal.filter(|_| shows_proposals).map(Into::into),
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
    pub fn new(entries: Vec<TimelineEntry>, meta: PageMeta, shows_proposals: bool) -> Self {
        Self {
            data: entries
                .into_iter()
                .map(|entry| TimelineEntryDto::new(entry, shows_proposals))
                .collect(),
            meta,
        }
    }
}
