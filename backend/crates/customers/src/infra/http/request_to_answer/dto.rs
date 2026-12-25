use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, clock};
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{AskedOf, RequestToAnswer};
use crate::application::usecases::erasure::to_answer::ListRequestsToAnswerResponse;
use crate::infra::http::options::{
    CustomerRequestKindDto, DataBlockDto, DocumentKindDto, iso_date,
};

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListRequestsToAnswerQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub struct RequestToAnswerListResponse {
    data: Vec<RequestToAnswerDto>,
    meta: PageMeta,
}

/// One of contest and departure is null, and the other says which route answers it.
#[derive(Serialize, ToSchema)]
struct RequestToAnswerDto {
    id: Uuid,
    kind: CustomerRequestKindDto,
    /// In a departure, the first name and the last initial. Null when this person does not see the customer now.
    customer_name: Option<String>,
    /// Only this data. Without block and document_kind, the whole customer.
    block: Option<DataBlockDto>,
    /// Only one file, of this kind.
    document_kind: Option<DocumentKindDto>,
    #[serde(with = "iso_date")]
    recorded_on: Date,
    /// The last day to contest: on the next one the data is erased. Null without a term.
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    answer_until: Option<Date>,
    /// The agency has the written request. Send it back with the answer.
    is_attached: bool,
    /// Answered in contestErasure, with this account active.
    contest: Option<RequestToContestDto>,
    /// Answered in answerCustomerRequest.
    departure: Option<RequestAfterLeavingDto>,
}

#[derive(Serialize, ToSchema)]
struct RequestToContestDto {
    workspace_id: Uuid,
    account_name: Option<String>,
    /// Null when this person does not see the customer now.
    reason: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct RequestAfterLeavingDto {
    departure_id: Uuid,
    agency_name: Option<String>,
    /// What to correct.
    note: Option<String>,
    /// The customer is in the individual account of this person, and any erasing is done there, after accepting the terms. About the whole customer, done is refused until the record there is anonymized. About one item, done is only recorded.
    has_arrived: bool,
    /// The customer is still held in the agency: the agency reads this answer, and done also erases there.
    is_held: bool,
    /// This person had removed the customer before leaving: the answer counts as for a held one.
    was_removed: bool,
    /// What was contested before leaving does not count here: it is asked again.
    contested_before: bool,
    /// This person recorded that the customer asked to be erased, whatever the agency answered.
    has_own_erasure_request: bool,
    /// Some property is of this departure, whoever is in it: erasing a customer may erase one too.
    has_properties: bool,
}

impl From<ListRequestsToAnswerResponse> for RequestToAnswerListResponse {
    fn from(response: ListRequestsToAnswerResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        }
    }
}

impl From<(RequestToAnswer, Option<String>)> for RequestToAnswerDto {
    fn from((request, name): (RequestToAnswer, Option<String>)) -> Self {
        let (contest, departure) = match request.asked {
            AskedOf::Broker { reason } => {
                let contest = RequestToContestDto {
                    workspace_id: request.workspace_id,
                    account_name: name,
                    reason,
                };
                (Some(contest), None)
            }
            AskedOf::WhoLeft(left) => {
                let departure = RequestAfterLeavingDto {
                    departure_id: left.departure_id,
                    agency_name: name,
                    note: left.note,
                    has_arrived: left.has_arrived,
                    is_held: left.is_held,
                    was_removed: left.was_removed,
                    contested_before: left.contested_before,
                    has_own_erasure_request: left.has_own_erasure_request,
                    has_properties: left.has_properties,
                };
                (None, Some(departure))
            }
        };
        Self {
            id: request.id,
            kind: request.kind.into(),
            customer_name: request.customer_name,
            block: request.block.map(Into::into),
            document_kind: request.document_kind.map(Into::into),
            recorded_on: clock::business_date(request.recorded_at),
            answer_until: request.answer_until,
            is_attached: request.is_attached,
            contest,
            departure,
        }
    }
}
