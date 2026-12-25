use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use time::macros::format_description;
use time::{Date, Time};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::FollowUpWhen;
use crate::application::usecases::follow_up::complete::FollowUpResult;
use crate::application::usecases::follow_up::list::{ListFollowUpsRequest, WhoseFollowUps};
use crate::application::usecases::follow_up::register::RegisterFollowUpRequest;
use crate::application::usecases::follow_up::{FollowUpFields, FollowUpView};
use crate::enterprise::value_objects::RecordKind;
use crate::infra::http::activity::DealLinkDto;
use crate::infra::http::deal::dto::PartyAccessDto;
use crate::infra::http::options::RecordKindDto;

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum FollowUpWhenDto {
    Late,
    Today,
    UntilToday,
    Next,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListFollowUpsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    #[param(inline)]
    when: Option<FollowUpWhenDto>,
    assignee: Option<String>,
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
}

impl TryFrom<ListFollowUpsQuery> for ListFollowUpsRequest {
    type Error = UseCaseError;

    fn try_from(query: ListFollowUpsQuery) -> Result<Self, Self::Error> {
        let whose = query
            .assignee
            .map(|value| match value.as_str() {
                "me" => Ok(WhoseFollowUps::Mine),
                "nobody" => Ok(WhoseFollowUps::Nobody),
                id => Uuid::parse_str(id)
                    .map(WhoseFollowUps::Member)
                    .map_err(|_| {
                        UseCaseError::validation("assignee", "Parâmetros de consulta inválidos.")
                    }),
            })
            .transpose()?;
        Ok(Self {
            when: query.when.map(|when| match when {
                FollowUpWhenDto::Late => FollowUpWhen::Late,
                FollowUpWhenDto::Today => FollowUpWhen::Today,
                FollowUpWhenDto::UntilToday => FollowUpWhen::UntilToday,
                FollowUpWhenDto::Next => FollowUpWhen::Next,
            }),
            whose,
            contact_id: query.contact_id,
            deal_id: query.deal_id,
            page: PageRequest::new(query.page, query.per_page)?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole follow-up: an omitted due_time or deal_id is erased. assignee_id is the id of a current member who sees the contact or, when there is one, the deal. Null or omitted keeps whoever is there, even someone who no longer sees it, unless the contact or the deal changes. And the contact takes part in the deal"
)]
pub struct FollowUpBody {
    #[schema(max_length = 200)]
    action: String,
    #[schema(format = Date)]
    due_on: String,
    #[schema(example = "14:30")]
    due_time: Option<String>,
    assignee_id: Option<Uuid>,
    contact_id: Uuid,
    deal_id: Option<Uuid>,
    seen: Option<SeenFollowUpBody>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The follow-up as the answer had it when the person started to edit, with the ids of assignee, contact and deal, null when they were. 409 refused, with the message to show, when it is no longer so, unless it already is what this request asks. Without it, the last save wins"
)]
pub struct SeenFollowUpBody {
    action: String,
    #[schema(format = Date)]
    due_on: String,
    #[schema(example = "14:30")]
    due_time: Option<String>,
    assignee_id: Option<Uuid>,
    contact_id: Uuid,
    deal_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "assignee_id is the id of a current member who sees the contact or, when there is one, the deal, and the contact takes part in the deal. action_id is made by the client once per form and repeated until an answer arrives: a repetition by the same person answers the first follow-up, whatever the other fields, and 404 when it was removed meanwhile. The code of somebody else of the workspace is 404. Without it, every request registers another one"
)]
pub struct RegisterFollowUpBody {
    action_id: Option<Uuid>,
    #[schema(max_length = 200)]
    action: String,
    #[schema(format = Date)]
    due_on: String,
    #[schema(example = "14:30")]
    due_time: Option<String>,
    assignee_id: Option<Uuid>,
    contact_id: Uuid,
    deal_id: Option<Uuid>,
}

impl TryFrom<RegisterFollowUpBody> for RegisterFollowUpRequest {
    type Error = UseCaseError;

    fn try_from(body: RegisterFollowUpBody) -> Result<Self, Self::Error> {
        let follow_up = FollowUpBody {
            action: body.action,
            due_on: body.due_on,
            due_time: body.due_time,
            assignee_id: body.assignee_id,
            contact_id: body.contact_id,
            deal_id: body.deal_id,
            seen: None,
        };
        Ok(Self {
            action_id: body.action_id,
            fields: follow_up.try_into()?,
        })
    }
}

impl FollowUpBody {
    pub fn take_seen(&mut self) -> Result<Option<FollowUpFields>, UseCaseError> {
        let seen = self.seen.take().map(|seen| FollowUpBody {
            action: seen.action,
            due_on: seen.due_on,
            due_time: seen.due_time,
            assignee_id: seen.assignee_id,
            contact_id: seen.contact_id,
            deal_id: seen.deal_id,
            seen: None,
        });
        seen.map(FollowUpFields::try_from).transpose()
    }
}

impl TryFrom<FollowUpBody> for FollowUpFields {
    type Error = UseCaseError;

    fn try_from(body: FollowUpBody) -> Result<Self, Self::Error> {
        let due_on = Date::parse(&body.due_on, format_description!("[year]-[month]-[day]"))
            .map_err(|_| UseCaseError::validation("due_on", "Informe uma data válida."))?;
        let due_time = body
            .due_time
            .map(|value| {
                Time::parse(&value, format_description!("[hour]:[minute]"))
                    .map_err(|_| UseCaseError::validation("due_time", "Informe um horário válido."))
            })
            .transpose()?;
        Ok(Self {
            contact_id: body.contact_id,
            deal_id: body.deal_id,
            assignee_id: body.assignee_id,
            action: body.action,
            due_on,
            due_time,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Both optional: with neither, nothing is recorded; a text without kind is a note"
)]
pub struct CompleteFollowUpBody {
    kind: Option<RecordKindDto>,
    #[schema(max_length = 2000)]
    text: Option<String>,
}

impl From<CompleteFollowUpBody> for Option<FollowUpResult> {
    fn from(body: CompleteFollowUpBody) -> Self {
        let text = body.text.filter(|text| !text.trim().is_empty());
        if body.kind.is_none() && text.is_none() {
            return None;
        }
        Some(FollowUpResult {
            kind: body.kind.map_or(RecordKind::Note, Into::into),
            text,
        })
    }
}

#[derive(Serialize, ToSchema)]
struct FollowUpPersonDto {
    id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "whatsapp is null when the person may not write to this customer any more, and the answer does not say why"
)]
struct FollowUpContactDto {
    id: Uuid,
    name: String,
    whatsapp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    access: Option<PartyAccessDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "assignee is null when who was in charge left the workspace or no longer sees the contact or, when there is one, the deal"
)]
struct FollowUpDto {
    id: Uuid,
    action: String,
    #[schema(format = Date)]
    due_on: String,
    #[schema(example = "14:30")]
    due_time: Option<String>,
    contact: FollowUpContactDto,
    deal: Option<DealLinkDto>,
    assignee: Option<FollowUpPersonDto>,
}

impl From<FollowUpView> for FollowUpDto {
    fn from(view: FollowUpView) -> Self {
        let record = view.record;
        let data = record.follow_up.data().clone();
        Self {
            id: record.follow_up.id(),
            action: data.action,
            due_on: data.due_on.to_string(),
            due_time: data
                .due_time
                .map(|time| format!("{:02}:{:02}", time.hour(), time.minute())),
            contact: FollowUpContactDto {
                id: data.contact_id,
                name: record.contact_name,
                whatsapp: record.contact_whatsapp,
                access: view.has_full_access.map(Into::into),
            },
            deal: data.deal_id.map(|id| DealLinkDto {
                id,
                property_title: record.property_title,
            }),
            assignee: view.assignee.map(|member| FollowUpPersonDto {
                id: member.id,
                name: member.name,
            }),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct FollowUpResponse {
    data: FollowUpDto,
}

impl From<FollowUpView> for FollowUpResponse {
    fn from(view: FollowUpView) -> Self {
        Self { data: view.into() }
    }
}

#[derive(Serialize, ToSchema)]
pub struct FollowUpListResponse {
    data: Vec<FollowUpDto>,
    meta: PageMeta,
}

impl FollowUpListResponse {
    pub fn new(follow_ups: Vec<FollowUpView>, meta: PageMeta) -> Self {
        Self {
            data: follow_ups.into_iter().map(Into::into).collect(),
            meta,
        }
    }
}
