use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use time::macros::format_description;
use time::{Date, Time};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{FollowUpWhen, VisitState};
use crate::application::usecases::follow_up::complete::{CompleteFollowUpRequest, FollowUpResult};
use crate::application::usecases::follow_up::list::{ListFollowUpsRequest, WhoseFollowUps};
use crate::application::usecases::follow_up::list_of_property::ListPropertyVisitsResponse;
use crate::application::usecases::follow_up::register::RegisterFollowUpRequest;
use crate::application::usecases::follow_up::{FollowUpFields, FollowUpView};
use crate::enterprise::entities::Visit;
use crate::enterprise::value_objects::RecordKind;
use crate::infra::http::activity::DealLinkDto;
use crate::infra::http::deal::dto::PartyAccessDto;
use crate::infra::http::options::{RecordKindDto, VisitOutcomeDto};
use crate::infra::http::period::period;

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
    #[param(format = Date)]
    from: Option<String>,
    #[param(format = Date)]
    to: Option<String>,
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
            period: period(query.from, query.to)?,
            whose,
            contact_id: query.contact_id,
            deal_id: query.deal_id,
            page: PageRequest::new(query.page, query.per_page)?,
        })
    }
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VisitStateDto {
    Scheduled,
    Happened,
}

impl From<Option<VisitStateDto>> for VisitState {
    fn from(state: Option<VisitStateDto>) -> Self {
        match state {
            None | Some(VisitStateDto::Scheduled) => Self::Scheduled,
            Some(VisitStateDto::Happened) => Self::Happened,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListPropertyVisitsQuery {
    #[param(inline)]
    pub state: Option<VisitStateDto>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Makes of the follow-up a visit, whose place is the text of action, as in Visita: Casa no Bueno. A visit has a due_time. property_id is of a property of the account that the person sees. 422 on visit to turn a follow-up into a visit and, while visits are turned off, to schedule one"
)]
pub struct VisitBody {
    property_id: Option<Uuid>,
    #[schema(max_length = 500)]
    note: Option<String>,
}

impl From<VisitBody> for Visit {
    fn from(body: VisitBody) -> Self {
        Self {
            property_id: body.property_id,
            note: body.note,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole follow-up: an omitted due_time or deal_id is erased, and an omitted visit is kept, without its property when action changes. assignee_id is the id of a current member who sees the contact or, when there is one, the deal. Null or omitted keeps whoever is there, even someone who no longer sees it, unless the contact or the deal changes. And the contact takes part in the deal"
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
    visit: Option<VisitBody>,
    seen: Option<SeenFollowUpBody>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The follow-up as the answer had it when the person started to edit, with the ids of assignee, contact and deal, null when they were. An omitted visit is not compared. 409 refused, with the message to show, when it is no longer so, unless it already is what this request asks. Without it, the last save wins"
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
    visit: Option<VisitBody>,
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
    visit: Option<VisitBody>,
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
            visit: body.visit,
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
        self.seen.take().map(FollowUpFields::try_from).transpose()
    }
}

impl TryFrom<SeenFollowUpBody> for FollowUpFields {
    type Error = UseCaseError;

    fn try_from(seen: SeenFollowUpBody) -> Result<Self, Self::Error> {
        FollowUpBody {
            action: seen.action,
            due_on: seen.due_on,
            due_time: seen.due_time,
            assignee_id: seen.assignee_id,
            contact_id: seen.contact_id,
            deal_id: seen.deal_id,
            visit: seen.visit,
            seen: None,
        }
        .try_into()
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
            visit: body.visit.map(Into::into),
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "All optional: without kind and text, nothing is recorded; a text without kind is a note. visit_outcome is only of a visit: with it kind is not read, text goes up to 500 characters, and the timeline gets a visit when it happened, or else a note. seen is as in updateFollowUp"
)]
pub struct CompleteFollowUpBody {
    kind: Option<RecordKindDto>,
    #[schema(max_length = 2000)]
    text: Option<String>,
    visit_outcome: Option<VisitOutcomeDto>,
    seen: Option<SeenFollowUpBody>,
}

impl CompleteFollowUpBody {
    pub fn into_request(self, id: Uuid) -> Result<CompleteFollowUpRequest, UseCaseError> {
        let text = self.text.filter(|text| !text.trim().is_empty());
        let result = match (self.visit_outcome, self.kind) {
            (Some(outcome), _) => Some(FollowUpResult::Visit {
                outcome: outcome.into(),
                text,
            }),
            (None, None) if text.is_none() => None,
            (None, kind) => Some(FollowUpResult::Record {
                kind: kind.map_or(RecordKind::Note, Into::into),
                text,
            }),
        };
        Ok(CompleteFollowUpRequest {
            id,
            result,
            seen: self.seen.map(FollowUpFields::try_from).transpose()?,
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
    /// Only when true, and for who had the record of this customer: it does not open any more.
    #[serde(skip_serializing_if = "Option::is_none")]
    is_removed: Option<bool>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "property_code is null when the property was removed or the person does not see it, and the answer does not say why: then there is no link to it"
)]
struct VisitDto {
    property_id: Option<Uuid>,
    property_code: Option<String>,
    note: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "assignee is null when who was in charge left the workspace or no longer sees the contact or, when there is one, the deal. visit comes only for a visit, also of one scheduled before visits were turned off"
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
    #[serde(skip_serializing_if = "Option::is_none")]
    visit: Option<VisitDto>,
    /// Only when true: in the list of a period, one that was already completed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    is_completed: bool,
}

impl From<FollowUpView> for FollowUpDto {
    fn from(view: FollowUpView) -> Self {
        let record = view.record;
        let data = record.follow_up.data().clone();
        Self {
            id: record.follow_up.id(),
            is_completed: record.follow_up.completed_at().is_some(),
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
                is_removed: (record.contact_is_removed && view.has_full_access != Some(false))
                    .then_some(true),
            },
            deal: data.deal_id.map(|id| DealLinkDto {
                id,
                property_title: record.property_title,
            }),
            assignee: view.assignee.map(|member| FollowUpPersonDto {
                id: member.id,
                name: member.name,
            }),
            visit: view.visit.map(|shown| VisitDto {
                property_id: shown.visit.property_id,
                property_code: shown.property_code,
                note: shown.visit.note,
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

#[derive(Serialize, ToSchema)]
pub struct PropertyVisitListResponse {
    data: Vec<FollowUpDto>,
    meta: PageMeta,
    customers: u64,
}

impl From<ListPropertyVisitsResponse> for PropertyVisitListResponse {
    fn from(response: ListPropertyVisitsResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
            customers: response.customers,
        }
    }
}
