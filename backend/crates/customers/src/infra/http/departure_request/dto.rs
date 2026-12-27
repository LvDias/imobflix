use serde::{Deserialize, Serialize};
use shared_kernel::clock;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::repositories::traits::{
    CustomerRequest, CustomerRequestReply, KeptByRental,
};
use crate::application::usecases::departure::request::FoundCustomer;
use crate::infra::http::options::{
    CustomerRequestAnswerDto, CustomerRequestKindDto, DataBlockDto, DocumentKindDto, iso_date,
};

#[derive(Deserialize, ToSchema)]
pub struct SearchDepartedCustomerBody {
    /// A whole CPF, CNPJ or WhatsApp.
    pub number: String,
    /// Of the person who asks. Required when the number may be a WhatsApp, which two people may share, also when it may be a CPF too; otherwise not needed.
    #[schema(max_length = 200)]
    pub name: Option<String>,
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
    /// Only for an erasure: every one of properties with has_other_owners false, in getErasureItems.
    #[serde(default)]
    pub erased_property_ids: Vec<Uuid>,
    /// Only for an erasure: the ids of every line of erased_property_authorizations.
    #[serde(default)]
    pub erased_authorization_ids: Vec<Uuid>,
    /// Only for an erasure: every one of erased_rental_files.
    #[serde(default)]
    pub erased_rental_file_ids: Vec<Uuid>,
    /// Only for an erasure: every one of leaving_units.
    #[serde(default)]
    pub leaving_unit_ids: Vec<Uuid>,
    /// The reservation_ids of every line of leaving_units.
    #[serde(default)]
    pub leaving_reservation_ids: Vec<Uuid>,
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
    /// expired: it ended without an answer of its own, and what waited was erased. cancelled: the agency gave it up, or it fell, while the customer was still there, also after done: nothing was erased.
    answer: Option<CustomerRequestAnswerDto>,
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    answered_on: Option<Date>,
    /// done or expired, and not erased yet: a rental that ended less than 5 years ago keeps the customer, who is erased on this day and does not arrive. Null in every other case.
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    kept_until: Option<Date>,
    /// done or expired, and not erased yet: the customer is in a rental in force, so there is no day to say. kept_until is null then, and gets a day once the rental ends.
    waits_for_rental: bool,
    contest_reason: Option<String>,
    /// Only this data. Without block and document_kind, the whole customer.
    block: Option<DataBlockDto>,
    /// Only one file, of this kind.
    document_kind: Option<DocumentKindDto>,
    /// The customer is still held in the agency: the agency reads this answer, and done also erases there.
    is_held: bool,
    /// This person had removed the customer before leaving. They stay in the agency and never go; the answer counts there as for a held one. Never true with is_held.
    was_removed: bool,
    /// The agency erased the customer, or this item, while still there, also against a contest when it had the written request: it does not go any more.
    was_applied: bool,
    /// Still in the agency, which has the written request: contesting counts only for what this person takes later. Send it back as saw_document.
    is_attached: bool,
    /// What was contested before leaving does not count here: it is asked again.
    contested_before: bool,
    /// Only for a held or removed customer: this person recorded that the customer asked to be erased, whatever the agency answered. If it agrees, the data is erased there also against a contest.
    has_own_erasure_request: bool,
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
            kept_until: request.kept_by.and_then(KeptByRental::until),
            waits_for_rental: request.kept_by == Some(KeptByRental::InForce),
            contest_reason: request.contest_reason,
            block: request.block.map(Into::into),
            document_kind: request.document_kind.map(Into::into),
            is_held: request.is_held,
            was_removed: request.was_removed,
            was_applied: request.was_applied,
            is_attached: request.is_attached,
            contested_before: request.contested_before,
            has_own_erasure_request: request.has_own_erasure_request,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct AnsweredCustomerRequestDto {
    /// The day when what waits is erased: a rental that ended less than 5 years ago still keeps it. Null when it was erased now, when the answer erases nothing, and with waits_for_rental.
    #[serde(with = "iso_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    kept_until: Option<Date>,
    /// Not erased: the customer is in a rental in force, and what waits is kept without a day to say.
    waits_for_rental: bool,
}

#[derive(Serialize, ToSchema)]
pub struct AnsweredCustomerRequestResponse {
    data: AnsweredCustomerRequestDto,
}

impl From<Option<KeptByRental>> for AnsweredCustomerRequestResponse {
    fn from(kept_by: Option<KeptByRental>) -> Self {
        Self {
            data: AnsweredCustomerRequestDto {
                kept_until: kept_by.and_then(KeptByRental::until),
                waits_for_rental: kept_by == Some(KeptByRental::InForce),
            },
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
    /// The is_attached the page showed, to contest while is_held or was_removed. false when it is not sent.
    #[serde(default)]
    saw_document: bool,
    /// The has_arrived the page showed, for done: with one item, nothing is erased in the account of this person. false when it is not sent.
    #[serde(default)]
    saw_arrival: bool,
    /// Required when done erases what waits.
    current_password: Option<String>,
}

impl AnswerCustomerRequestBody {
    pub fn into_parts(self) -> (CustomerRequestReply, Option<String>) {
        let reply = match self.answer {
            CustomerRequestReplyDto::Done => CustomerRequestReply::Done {
                saw_arrival: self.saw_arrival,
            },
            CustomerRequestReplyDto::Contested => CustomerRequestReply::Contested {
                reason: self.reason.unwrap_or_default(),
                saw_document: self.saw_document,
            },
        };
        (reply, self.current_password)
    }
}
