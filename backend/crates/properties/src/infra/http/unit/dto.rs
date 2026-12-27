use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{UnitEvent, UnitFilter};
use crate::application::usecases::unit::UnitView;
use crate::application::usecases::unit::add::AddUnitRequest;
use crate::application::usecases::unit::change::ChangeUnitRequest;
use crate::application::usecases::unit::list::ListUnitsRequest;
use crate::enterprise::entities::{DealStanding, UnitAction, UnitData};
use crate::infra::http::options::{UnitHistoryKindDto, UnitSituationDto};
use crate::infra::http::property::dto::PropertyAuthorDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListUnitsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    floor_plan_id: Option<Uuid>,
    /// Only the removed ones, instead of the others.
    #[serde(default)]
    #[param(required = false)]
    removed: bool,
}

impl ListUnitsQuery {
    pub fn request(self, development_id: Uuid) -> Result<ListUnitsRequest, UseCaseError> {
        Ok(ListUnitsRequest {
            development_id,
            filter: UnitFilter {
                floor_plan_id: self.floor_plan_id,
                is_removed: self.removed,
            },
            page: PageRequest::new(self.page, self.per_page)?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole unit: a field left out is saved empty. Block and number are unique in the development. Without price_cents, the price is the one of the floor plan"
)]
pub struct UnitTerms {
    floor_plan_id: Uuid,
    #[schema(max_length = 50)]
    block: Option<String>,
    #[schema(max_length = 50)]
    number: String,
    #[schema(max_length = 50)]
    floor: Option<String>,
    price_cents: Option<i64>,
}

impl From<UnitTerms> for UnitData {
    fn from(terms: UnitTerms) -> Self {
        Self {
            floor_plan_id: terms.floor_plan_id,
            block: terms.block,
            number: terms.number,
            floor: terms.floor,
            price_cents: terms.price_cents,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "action_id is made once per form: a repetition by the same person answers the first unit"
)]
pub struct AddUnitBody {
    action_id: Uuid,
    unit: UnitTerms,
}

impl AddUnitBody {
    pub fn request(self, development_id: Uuid) -> AddUnitRequest {
        AddUnitRequest {
            development_id,
            action_id: self.action_id,
            data: self.unit.into(),
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateUnitBody {
    version: i64,
    unit: UnitTerms,
}

#[derive(Deserialize, ToSchema)]
pub struct UnitVersionBody {
    pub version: i64,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "What the developer already confirmed: nothing is reserved there. The deal is open and linked to this unit. action_id is made once per form: a repetition by the same person writes nothing. accepts_missing_registration is only asked when the development has no registration_number"
)]
pub struct ReserveUnitBody {
    version: i64,
    action_id: Uuid,
    deal_id: Uuid,
    /// In the future.
    #[serde(with = "time::serde::rfc3339")]
    ends_at: OffsetDateTime,
    #[serde(default)]
    accepts_missing_registration: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct RenewReservationBody {
    version: i64,
    /// In the future.
    #[serde(with = "time::serde::rfc3339")]
    ends_at: OffsetDateTime,
}

pub fn changed(ids: (Uuid, Uuid), version: i64, action: UnitAction) -> ChangeUnitRequest {
    ChangeUnitRequest {
        ids,
        version,
        action,
        accepts_missing_registration: false,
    }
}

impl UpdateUnitBody {
    pub fn request(self, ids: (Uuid, Uuid)) -> ChangeUnitRequest {
        changed(ids, self.version, UnitAction::Change(self.unit.into()))
    }
}

impl ReserveUnitBody {
    pub fn request(self, ids: (Uuid, Uuid)) -> ChangeUnitRequest {
        let action = UnitAction::Reserve {
            action_id: self.action_id,
            deal_id: self.deal_id,
            ends_at: self.ends_at,
        };
        ChangeUnitRequest {
            accepts_missing_registration: self.accepts_missing_registration,
            ..changed(ids, self.version, action)
        }
    }
}

impl RenewReservationBody {
    pub fn request(self, ids: (Uuid, Uuid)) -> ChangeUnitRequest {
        changed(ids, self.version, UnitAction::Renew(self.ends_at))
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "deal_id is null for who does not see the deal and once its customer was anonymized. Nothing here says who the customer is"
)]
struct UnitReservationDto {
    #[serde(with = "time::serde::rfc3339")]
    ends_at: OffsetDateTime,
    /// The deal goes on, and with this unit.
    is_deal_open: bool,
    deal_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What the broker was told: the official situation is the one of the developer. reservation is the one that nobody answered yet, also after its end"
)]
pub struct UnitDto {
    id: Uuid,
    development_id: Uuid,
    floor_plan_id: Uuid,
    version: i64,
    block: Option<String>,
    number: String,
    floor: Option<String>,
    price_cents: Option<i64>,
    situation: UnitSituationDto,
    /// The day of the last check with the developer.
    #[schema(format = Date)]
    checked_on: String,
    is_removed: bool,
    reservation: Option<UnitReservationDto>,
}

impl From<UnitView> for UnitDto {
    fn from(view: UnitView) -> Self {
        let situation = view.unit.situation(view.now).into();
        let record = view.unit.record().clone();
        Self {
            id: record.id,
            development_id: record.development_id,
            floor_plan_id: record.data.floor_plan_id,
            version: record.version,
            block: record.data.block,
            number: record.data.number,
            floor: record.data.floor,
            price_cents: record.data.price_cents,
            situation,
            checked_on: record.checked_on.to_string(),
            is_removed: record.is_removed,
            reservation: record.reservation.map(|reservation| UnitReservationDto {
                ends_at: reservation.ends_at,
                is_deal_open: reservation.deal == DealStanding::Open,
                deal_id: reservation.deal_id,
            }),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct UnitResponse {
    pub data: UnitDto,
}

#[derive(Serialize, ToSchema)]
pub struct UnitListResponse {
    data: Vec<UnitDto>,
    meta: PageMeta,
}

impl UnitListResponse {
    pub fn new(units: Vec<UnitView>, meta: PageMeta) -> Self {
        Self {
            data: units.into_iter().map(Into::into).collect(),
            meta,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "from_ends_at and to_ends_at are the end of the reservation before and after. changed_by is null when the person left the account. Never a deal nor a customer"
)]
struct UnitHistoryDto {
    kind: UnitHistoryKindDto,
    #[serde(with = "time::serde::rfc3339::option")]
    from_ends_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    to_ends_at: Option<OffsetDateTime>,
    changed_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct UnitHistoryListResponse {
    data: Vec<UnitHistoryDto>,
    meta: PageMeta,
}

impl UnitHistoryListResponse {
    pub fn new(events: Vec<(UnitEvent, Option<String>)>, meta: PageMeta) -> Self {
        let shown = |(event, name): (UnitEvent, Option<String>)| UnitHistoryDto {
            kind: event.kind.into(),
            from_ends_at: event.from_ends_at,
            to_ends_at: event.to_ends_at,
            changed_by: name.map(|name| PropertyAuthorDto { name }),
            changed_at: event.changed_at,
        };
        Self {
            data: events.into_iter().map(shown).collect(),
            meta,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ReservationNoticeDto {
    development_name: String,
    unit: UnitDto,
}

#[derive(Serialize, ToSchema)]
pub struct ReservationNoticeListResponse {
    data: Vec<ReservationNoticeDto>,
    meta: PageMeta,
}

impl ReservationNoticeListResponse {
    pub fn new(notices: Vec<(UnitView, String)>, meta: PageMeta) -> Self {
        let shown = |(unit, development_name): (UnitView, String)| ReservationNoticeDto {
            development_name,
            unit: unit.into(),
        };
        Self {
            data: notices.into_iter().map(shown).collect(),
            meta,
        }
    }
}
