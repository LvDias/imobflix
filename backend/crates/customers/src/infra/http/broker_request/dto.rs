use serde::{Deserialize, Serialize};
use shared_kernel::clock;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::repositories::traits::{
    BrokerRequestAnswer, CustomerPlace, KnownCustomer, ShownToErase, WaitingErasure,
};
use crate::application::usecases::departure::broker_request::{
    ListedBrokerRequest, WaitingErasures,
};
use crate::infra::http::options::{CustomerRequestKindDto, iso_date};

#[derive(Deserialize, ToSchema)]
pub struct SearchKnownCustomerBody {
    /// A whole CPF, CNPJ or WhatsApp.
    pub number: String,
}

#[derive(Serialize, ToSchema)]
pub struct KnownCustomerListResponse {
    data: Vec<KnownCustomerDto>,
}

#[derive(Serialize, ToSchema)]
struct KnownCustomerDto {
    contact_id: Uuid,
    /// The first name and the last initial, as this person knew them.
    name: String,
}

impl From<Vec<KnownCustomer>> for KnownCustomerListResponse {
    fn from(found: Vec<KnownCustomer>) -> Self {
        let found = found.into_iter().map(|one| KnownCustomerDto {
            contact_id: one.contact_id,
            name: one.name,
        });
        Self {
            data: found.collect(),
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct RecordBrokerRequestBody {
    pub kind: CustomerRequestKindDto,
    /// What to correct, without the new value. Required for a correction, and refused for an erasure.
    #[schema(max_length = 500)]
    pub note: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct BrokerRequestListResponse {
    data: Vec<BrokerRequestDto>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum CustomerPlaceDto {
    Left,
    Held,
    Removed,
}

impl From<CustomerPlace> for CustomerPlaceDto {
    fn from(place: CustomerPlace) -> Self {
        match place {
            CustomerPlace::Left => Self::Left,
            CustomerPlace::Held => Self::Held,
            CustomerPlace::Removed => Self::Removed,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct BrokerRequestDto {
    id: Uuid,
    departure_id: Uuid,
    /// Who left and recorded it.
    broker_name: Option<String>,
    #[serde(with = "iso_date")]
    left_on: Date,
    contact_id: Uuid,
    /// The first name and the last initial, as who left knew them.
    customer_name: String,
    /// left: done erases only the copy of the agency. held: done erases everything. removed: erased in the list of the removed ones, which ends this request; while a request of the agency to erase the whole customer is open, done erases everything here instead, with saw_held false.
    place: CustomerPlaceDto,
    /// Only with place left, and only for an erasure. The term already erased the copy of the agency, and the person is still an owner of a property, or gave an authorization, there: done takes them out of these too, and the record has no page to open.
    is_copy_erased: bool,
    /// done to an erasure would wait: the agency keeps the only copy of a property that left with the broker and names the person. False again once that copy is made, and nothing says that it was.
    waits_for_property_copy: bool,
    kind: CustomerRequestKindDto,
    /// What to correct.
    note: Option<String>,
    #[serde(with = "iso_date")]
    recorded_on: Date,
    /// Without an answer for 10 days. Nothing is erased because of it.
    is_late: bool,
}

impl From<Vec<ListedBrokerRequest>> for BrokerRequestListResponse {
    fn from(listed: Vec<ListedBrokerRequest>) -> Self {
        let listed = listed.into_iter().map(|one| BrokerRequestDto {
            id: one.request.id,
            departure_id: one.request.departure_id,
            broker_name: one.broker_name,
            left_on: clock::business_date(one.request.left_at),
            contact_id: one.request.contact_id,
            customer_name: one.request.customer_name,
            place: one.request.place.into(),
            is_copy_erased: one.request.is_copy_erased,
            waits_for_property_copy: one.request.waits_for_property_copy,
            kind: one.request.kind.into(),
            note: one.request.note,
            recorded_on: clock::business_date(one.request.recorded_at),
            is_late: one.is_late,
        });
        Self {
            data: listed.collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ErasureToConfirmListResponse {
    data: Vec<ErasureToConfirmDto>,
    /// Requests recorded after they left, which wait by themselves: the agency keeps the only copy of a property that left with the broker and names the person. Never which property. One leaves the list only when the routine runs: once that copy is made, never because the property arrived, or once the agency loses its own copy. Who a closed deal keeps is never here.
    waits_for_property_copy: Vec<ErasureToConfirmDto>,
}

#[derive(Serialize, ToSchema)]
struct ErasureToConfirmDto {
    /// For getErasureItems and confirmErasureItems, which take it out of this list.
    contact_id: Uuid,
    /// null: the agency has no copy of the customer any more.
    customer_name: Option<String>,
    departure_id: Uuid,
    /// Who left.
    broker_name: Option<String>,
    #[serde(with = "iso_date")]
    left_on: Date,
}

impl From<(WaitingErasure, Option<String>)> for ErasureToConfirmDto {
    fn from((one, broker_name): (WaitingErasure, Option<String>)) -> Self {
        Self {
            contact_id: one.contact_id,
            customer_name: one.customer_name,
            departure_id: one.departure_id,
            broker_name,
            left_on: clock::business_date(one.left_at),
        }
    }
}

impl From<WaitingErasures> for ErasureToConfirmListResponse {
    fn from(waiting: WaitingErasures) -> Self {
        let listed = |waiting: Vec<_>| waiting.into_iter().map(Into::into).collect();
        Self {
            data: listed(waiting.to_confirm),
            waits_for_property_copy: listed(waiting.for_property_copy),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum BrokerRequestAnswerDto {
    Done,
    Refused,
}

#[derive(Deserialize, ToSchema)]
pub struct AnswerBrokerRequestBody {
    /// refused: only an erasure.
    answer: BrokerRequestAnswerDto,
    /// Required to refuse.
    #[schema(max_length = 500)]
    reason: Option<String>,
    /// Required when done erases.
    current_password: Option<String>,
    /// Required when done erases: whether the page showed place held, where everything is erased.
    saw_held: Option<bool>,
    /// Only when done erases: every one of properties with has_other_owners false, in getErasureItems.
    #[serde(default)]
    erased_property_ids: Vec<Uuid>,
    /// Only when done erases: the ids of every line of erased_property_authorizations.
    #[serde(default)]
    erased_authorization_ids: Vec<Uuid>,
    /// Only when done erases: every one of erased_rental_files.
    #[serde(default)]
    erased_rental_file_ids: Vec<Uuid>,
    /// Only when done erases: every one of leaving_units.
    #[serde(default)]
    leaving_unit_ids: Vec<Uuid>,
    /// The reservation_ids of every line of leaving_units.
    #[serde(default)]
    leaving_reservation_ids: Vec<Uuid>,
}

impl AnswerBrokerRequestBody {
    pub fn into_parts(self) -> (BrokerRequestAnswer, Option<String>) {
        let answer = match self.answer {
            BrokerRequestAnswerDto::Done => BrokerRequestAnswer::Done {
                saw_held: self.saw_held,
                shown: ShownToErase {
                    property_ids: self.erased_property_ids,
                    authorization_ids: self.erased_authorization_ids,
                    rental_file_ids: self.erased_rental_file_ids,
                    unit_ids: self.leaving_unit_ids,
                    reservation_ids: self.leaving_reservation_ids,
                },
            },
            BrokerRequestAnswerDto::Refused => BrokerRequestAnswer::Refused {
                reason: self.reason.unwrap_or_default(),
            },
        };
        (answer, self.current_password)
    }
}
