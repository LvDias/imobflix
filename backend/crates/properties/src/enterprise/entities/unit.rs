use shared_kernel::{UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::property::MAX_CENTS;
use crate::enterprise::value_objects::{UnitEventKind, text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitData {
    pub floor_plan_id: Uuid,
    pub block: Option<String>,
    pub number: String,
    pub floor: Option<String>,
    /// Without it, the price is the one of the floor plan.
    pub price_cents: Option<i64>,
}

impl UnitData {
    fn checked(mut self) -> Result<Self, UseCaseError> {
        self.block = text::line("block", self.block, text::BLOCK)?;
        let message = "Informe o número da unidade.";
        self.number = text::required("number", self.number, text::UNIT, message)?;
        self.floor = text::line("floor", self.floor, text::UNIT)?;
        if self
            .price_cents
            .is_some_and(|cents| !(1..=MAX_CENTS).contains(&cents))
        {
            return Err(UseCaseError::validation(
                "price_cents",
                "Informe um preço maior que zero, até R$ 999.999.999,99.",
            ));
        }
        Ok(self)
    }

    /// Only the names, for the audit.
    pub fn changed_fields(&self, after: &Self) -> Vec<&'static str> {
        [
            ("floor_plan_id", self.floor_plan_id != after.floor_plan_id),
            ("block", self.block != after.block),
            ("number", self.number != after.number),
            ("floor", self.floor != after.floor),
            ("price_cents", self.price_cents != after.price_cents),
        ]
        .into_iter()
        .filter_map(|(field, is_changed)| is_changed.then_some(field))
        .collect()
    }
}

/// What became of the deal of a reservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DealStanding {
    /// It goes on, and with this unit.
    Open,
    /// It was closed with this unit, and the sale is still to be marked.
    Won,
    /// It was lost, or left this unit.
    Over,
    /// It was removed, erased or left the account.
    Gone,
}

/// The one that nobody answered yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reservation {
    pub id: Uuid,
    /// `None` once its customer was anonymized, and for who does not see the deal.
    pub deal_id: Option<Uuid>,
    pub ends_at: OffsetDateTime,
    pub deal: DealStanding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitSituation {
    Available,
    Reserved,
    /// The day and time passed, and nobody answered yet.
    Expired,
    /// The deal was closed, lost, removed, erased or left without this unit.
    DealEnded,
    Sold,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitAction {
    Change(UnitData),
    Check,
    Reserve {
        action_id: Uuid,
        deal_id: Uuid,
        ends_at: OffsetDateTime,
    },
    Renew(OffsetDateTime),
    Release,
    Sell,
    UndoSale,
    Remove,
    Restore,
}

impl UnitAction {
    pub fn kind(&self) -> UnitEventKind {
        match self {
            Self::Change(_) => UnitEventKind::Changed,
            Self::Check => UnitEventKind::Checked,
            Self::Reserve { .. } => UnitEventKind::Reserved,
            Self::Renew(_) => UnitEventKind::Renewed,
            Self::Release => UnitEventKind::Released,
            Self::Sell => UnitEventKind::Sold,
            Self::UndoSale => UnitEventKind::SaleUndone,
            Self::Remove => UnitEventKind::Removed,
            Self::Restore => UnitEventKind::Restored,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub development_id: Uuid,
    pub version: i64,
    /// The day somebody last asked the developer.
    pub checked_on: Date,
    pub is_sold: bool,
    pub is_removed: bool,
    pub reservation: Option<Reservation>,
    pub data: UnitData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit(UnitRecord);

fn refused(message: &str) -> UseCaseError {
    UseCaseError::Refused(message.into())
}

fn check_end(ends_at: OffsetDateTime, now: OffsetDateTime) -> Result<(), UseCaseError> {
    match ends_at > now {
        true => Ok(()),
        false => Err(UseCaseError::validation(
            "ends_at",
            "Escolha um dia e uma hora que ainda não passaram.",
        )),
    }
}

impl Unit {
    pub fn new(
        workspace_id: Uuid,
        development_id: Uuid,
        data: UnitData,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        Ok(Self(UnitRecord {
            id: Uuid::now_v7(),
            workspace_id,
            development_id,
            version: 1,
            checked_on: today,
            is_sold: false,
            is_removed: false,
            reservation: None,
            data: data.checked()?,
        }))
    }

    pub fn restore(record: UnitRecord) -> Self {
        Self(record)
    }

    pub fn record(&self) -> &UnitRecord {
        &self.0
    }

    pub fn situation(&self, now: OffsetDateTime) -> UnitSituation {
        match self.0.reservation {
            _ if self.0.is_sold => UnitSituation::Sold,
            None => UnitSituation::Available,
            Some(reservation) if reservation.deal != DealStanding::Open => UnitSituation::DealEnded,
            Some(reservation) if reservation.ends_at <= now => UnitSituation::Expired,
            Some(_) => UnitSituation::Reserved,
        }
    }

    /// What `action` makes of this unit, asked again with the unit locked. That it was just reserved is said
    /// before that the page is old, because it is the reason.
    pub fn after(
        &self,
        expected_version: i64,
        action: &UnitAction,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        let mut next = self.0.clone();
        if next.is_removed != matches!(action, UnitAction::Restore) {
            return Err(UseCaseError::NotFound("unit"));
        }
        let is_reserved = self.situation(now) == UnitSituation::Reserved;
        if is_reserved && matches!(action, UnitAction::Reserve { .. }) {
            return Err(refused("Esta unidade acabou de ser reservada."));
        }
        let is_won = next
            .reservation
            .is_some_and(|one| one.deal == DealStanding::Won);
        // Removing would close the reservation, and a restored unit would say that it is available.
        if is_won && matches!(action, UnitAction::Reserve { .. } | UnitAction::Remove) {
            return Err(refused(
                "O negócio desta reserva foi fechado. Marque a unidade como vendida ou libere a reserva antes.",
            ));
        }
        if next.version != expected_version {
            return Err(UseCaseError::Conflict("unit".into()));
        }
        next.version += 1;
        match action {
            UnitAction::Change(data) => next.data = data.clone().checked()?,
            UnitAction::Check => next.checked_on = clock::business_date(now),
            UnitAction::Reserve {
                deal_id, ends_at, ..
            } => {
                if next.is_sold {
                    return Err(refused("Esta unidade está marcada como vendida."));
                }
                check_end(*ends_at, now)?;
                next.reservation = Some(Reservation {
                    id: Uuid::now_v7(),
                    deal_id: Some(*deal_id),
                    ends_at: *ends_at,
                    deal: DealStanding::Open,
                });
            }
            UnitAction::Renew(ends_at) => {
                let reservation = next.reservation.ok_or_else(not_reserved)?;
                if reservation.deal != DealStanding::Open {
                    return Err(deal_ended());
                }
                check_end(*ends_at, now)?;
                next.reservation = Some(Reservation {
                    ends_at: *ends_at,
                    ..reservation
                });
            }
            UnitAction::Release => {
                next.reservation.take().ok_or_else(not_reserved)?;
            }
            UnitAction::Sell | UnitAction::Remove if is_reserved => {
                return Err(refused(match action {
                    UnitAction::Sell => {
                        "Esta unidade está reservada. Libere a reserva antes de marcar como vendida."
                    }
                    _ => "Esta unidade está reservada. Libere a reserva antes de remover.",
                }));
            }
            UnitAction::Sell => {
                next.reservation = None;
                next.is_sold = true;
            }
            UnitAction::UndoSale => next.is_sold = false,
            UnitAction::Remove => {
                next.reservation = None;
                next.is_removed = true;
            }
            UnitAction::Restore => next.is_removed = false,
        }
        Ok(Self(next))
    }
}

pub fn not_reserved() -> UseCaseError {
    refused("Esta unidade não está mais reservada.")
}

pub fn deal_ended() -> UseCaseError {
    refused("O negócio desta reserva não está mais aberto.")
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const NOON: OffsetDateTime = datetime!(2027-01-05 12:00 -3);
    const TWO: OffsetDateTime = datetime!(2027-01-05 14:00 -3);

    fn unit() -> Unit {
        let data = UnitData {
            floor_plan_id: Uuid::now_v7(),
            block: Some(" A ".into()),
            number: "101".into(),
            floor: None,
            price_cents: None,
        };
        let today = clock::business_date(NOON);
        Unit::new(Uuid::now_v7(), Uuid::now_v7(), data, today).unwrap()
    }

    fn reserve(ends_at: OffsetDateTime) -> UnitAction {
        UnitAction::Reserve {
            action_id: Uuid::now_v7(),
            deal_id: Uuid::now_v7(),
            ends_at,
        }
    }

    fn message(result: Result<Unit, UseCaseError>) -> String {
        result.unwrap_err().body().error.message
    }

    #[test]
    fn a_reservation_until_two_is_in_force_until_the_second_before() {
        let reserved = unit().after(1, &reserve(TWO), NOON).unwrap();
        let second_before = datetime!(2027-01-05 13:59:59 -3);
        let ten_past = datetime!(2027-01-05 14:10 -3);
        assert_eq!(reserved.situation(second_before), UnitSituation::Reserved);
        assert_eq!(reserved.situation(TWO), UnitSituation::Expired);

        let later = datetime!(2027-01-06 14:00 -3);
        let renewed = reserved.after(2, &UnitAction::Renew(later), ten_past);
        let renewed = renewed.unwrap();
        assert_eq!(renewed.situation(ten_past), UnitSituation::Reserved);
        // Also for who still has the page of before.
        let refused = renewed.after(2, &reserve(later), ten_past);
        assert_eq!(message(refused), "Esta unidade acabou de ser reservada.");

        // Nobody renewed: another deal takes it, and whoever sells does not wait.
        let taken = reserved.after(2, &reserve(later), ten_past).unwrap();
        assert_ne!(taken.record().reservation, reserved.record().reservation);
        let sold = reserved.after(2, &UnitAction::Sell, ten_past).unwrap();
        assert_eq!(sold.situation(ten_past), UnitSituation::Sold);
        assert!(sold.record().reservation.is_none());
    }

    #[test]
    fn a_reservation_in_force_stops_the_sale_and_the_removal_until_its_deal_ends() {
        let reserved = unit().after(1, &reserve(TWO), NOON).unwrap();
        for action in [UnitAction::Sell, UnitAction::Remove] {
            let refused = reserved.after(2, &action, NOON).unwrap_err();
            assert_eq!(refused.status().as_u16(), 409);
        }
        for deal in [DealStanding::Won, DealStanding::Over, DealStanding::Gone] {
            let mut record = reserved.record().clone();
            record.reservation = record.reservation.map(|reservation| Reservation {
                deal,
                ..reservation
            });
            let ended = Unit::restore(record);
            // Also after its day and time.
            for now in [NOON, TWO] {
                let later = TWO + time::Duration::DAY;
                assert_eq!(ended.situation(now), UnitSituation::DealEnded);
                assert!(ended.after(2, &UnitAction::Renew(later), now).is_err());
                assert!(ended.after(2, &UnitAction::Sell, now).is_ok());
                assert!(ended.after(2, &UnitAction::Release, now).is_ok());
                let reserved = ended.after(2, &reserve(later), now);
                assert_eq!(reserved.is_err(), deal == DealStanding::Won, "{deal:?}");
                let removed = ended.after(2, &UnitAction::Remove, now);
                assert_eq!(removed.is_err(), deal == DealStanding::Won, "{deal:?}");
            }
        }
    }

    #[test]
    fn the_end_is_in_the_future_and_an_old_page_changes_nothing() {
        for action in [reserve(NOON), reserve(NOON - time::Duration::DAY)] {
            let error = unit().after(1, &action, NOON).unwrap_err();
            assert_eq!(error.body().error.field.as_deref(), Some("ends_at"));
        }
        let old = unit().after(2, &UnitAction::Check, NOON).unwrap_err();
        assert_eq!(old.status().as_u16(), 409);
        let removed = unit().after(1, &UnitAction::Remove, NOON).unwrap();
        assert!(removed.after(2, &UnitAction::Check, NOON).is_err());
        assert!(removed.after(2, &UnitAction::Restore, NOON).is_ok());
    }

    #[test]
    fn texts_and_price_are_checked() {
        let first = unit();
        let data = &first.record().data;
        assert_eq!(data.block.as_deref(), Some("A"));
        for (field, wrong) in [
            (
                "number",
                UnitData {
                    number: " ".into(),
                    ..data.clone()
                },
            ),
            (
                "price_cents",
                UnitData {
                    price_cents: Some(0),
                    ..data.clone()
                },
            ),
        ] {
            let error = first.after(1, &UnitAction::Change(wrong), NOON);
            let error = error.unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some(field));
        }
    }
}
