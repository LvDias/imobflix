use serde::{Deserialize, Serialize};
use shared_kernel::clock;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::repositories::traits::{CustomerRequest, CustomerRequestReply};
use crate::application::usecases::departure::request::FoundCustomer;
use crate::infra::http::options::{CustomerRequestAnswerDto, CustomerRequestKindDto, iso_date};

#[derive(Deserialize, ToSchema)]
pub struct SearchDepartedCustomerBody {
    /// A whole CPF, CNPJ or WhatsApp.
    pub number: String,
}

#[derive(Serialize, ToSchema)]
pub struct FoundCustomerListResponse {
    data: Vec<FoundCustomerDto>,
}

/// The name of the customer is not said, nor whether they arrived.
#[derive(Serialize, ToSchema)]
struct FoundCustomerDto {
    departure_id: Uuid,
    contact_id: Uuid,
    broker_name: Option<String>,
    #[serde(with = "iso_date")]
    left_on: Date,
}

impl From<Vec<FoundCustomer>> for FoundCustomerListResponse {
    fn from(found: Vec<FoundCustomer>) -> Self {
        let found = found.into_iter().map(|one| FoundCustomerDto {
            departure_id: one.departure_id,
            contact_id: one.contact_id,
            broker_name: one.broker_name,
            left_on: one.left_on,
        });
        Self {
            data: found.collect(),
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct RecordCustomerRequestBody {
    pub kind: CustomerRequestKindDto,
    /// What to correct, without the new value. Required for a correction, and refused for an erasure.
    #[schema(max_length = 500)]
    pub note: Option<String>,
    /// Required for an erasure.
    pub current_password: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct CustomerRequestListResponse {
    data: Vec<CustomerRequestDto>,
}

#[derive(Serialize, ToSchema)]
struct CustomerRequestDto {
    id: Uuid,
    kind: CustomerRequestKindDto,
    /// The first name and the last initial. Null after the answer.
    customer_name: Option<String>,
    /// What to correct. Null after the answer.
    note: Option<String>,
    #[serde(with = "iso_date")]
    recorded_on: Date,
    /// The last day to contest: on the next one, what waits is erased. Null without a term.
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    answer_until: Option<Date>,
    /// The customer is in the individual account of this person, and an erasure is answered there.
    has_arrived: bool,
    /// Link to the customer. Null while they did not arrive, or when they are not there any more.
    arrived_contact_id: Option<Uuid>,
    /// expired: nobody answered in time, and what waited was erased.
    answer: Option<CustomerRequestAnswerDto>,
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    answered_on: Option<Date>,
    contest_reason: Option<String>,
}

impl From<Vec<CustomerRequest>> for CustomerRequestListResponse {
    fn from(requests: Vec<CustomerRequest>) -> Self {
        Self {
            data: requests.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<CustomerRequest> for CustomerRequestDto {
    fn from(request: CustomerRequest) -> Self {
        let (answer, answered_at) = request.answer.unzip();
        Self {
            id: request.id,
            kind: request.kind.into(),
            customer_name: request.customer_name,
            note: request.note,
            recorded_on: clock::business_date(request.recorded_at),
            answer_until: request.answer_until,
            has_arrived: request.has_arrived,
            arrived_contact_id: request.arrived_contact_id,
            answer: answer.map(Into::into),
            answered_on: answered_at.map(clock::business_date),
            contest_reason: request.contest_reason,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum CustomerRequestReplyDto {
    Done,
    Contested,
}

#[derive(Deserialize, ToSchema)]
pub struct AnswerCustomerRequestBody {
    answer: CustomerRequestReplyDto,
    /// Required to contest.
    #[schema(max_length = 500)]
    reason: Option<String>,
    /// Required when done erases what waits.
    current_password: Option<String>,
}

impl AnswerCustomerRequestBody {
    pub fn into_parts(self) -> (CustomerRequestReply, Option<String>) {
        let reply = match self.answer {
            CustomerRequestReplyDto::Done => CustomerRequestReply::Done,
            CustomerRequestReplyDto::Contested => CustomerRequestReply::Contested {
                reason: self.reason.unwrap_or_default(),
            },
        };
        (reply, self.current_password)
    }
}
