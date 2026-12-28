mod changes;

use std::collections::BTreeMap;
use std::fmt;

use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

pub use changes::{AdjustmentForm, EndingForm, NOT_THE_OWNER, NewRent, RentalSteps};

use super::property::MAX_CENTS;
use crate::enterprise::value_objects::{
    RentReceiver, RentalFeeBase, RentalGuarantee, RentalKind, RentalRole, rental_math, text,
};

const MAX_PARTIES: usize = 10;
pub(super) const YEARS: std::ops::RangeInclusive<i32> = 1950..=2100;
const NOTICE: Duration = Duration::days(30);
const NOTICE_OF_END: Duration = Duration::days(60);
pub(super) const PRICE: &str = "Informe um valor maior que zero, até R$ 999.999.999,99.";
pub(super) const CHARGE: &str = "Informe um valor de zero até R$ 999.999.999,99.";
const DAY: &str = "Informe um dia de 1 a 31.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RentalFee {
    Amount(i64),
    Percentage(Decimal, RentalFeeBase),
}

/// Only when the person manages the rental after it starts.
#[derive(Clone, PartialEq, Eq)]
pub struct Management {
    pub rent_receiver: RentReceiver,
    pub fee: Option<RentalFee>,
    pub transfer_day: Option<i16>,
}

/// What was agreed. `ends_on` is empty when it has no end, and `rent_cents` is the rent before any
/// adjustment.
#[derive(Clone, PartialEq, Eq)]
pub struct RentalTerms {
    pub kind: RentalKind,
    pub landlord_ids: Vec<Uuid>,
    pub tenant_ids: Vec<Uuid>,
    pub guarantor_ids: Vec<Uuid>,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
    pub rent_cents: i64,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax_cents: Option<i64>,
    pub due_day: i16,
    pub guarantee: Option<RentalGuarantee>,
    pub guarantee_ends_on: Option<Date>,
    pub adjustment_index: Option<String>,
    pub next_adjustment_on: Option<Date>,
    pub management: Option<Management>,
    pub brokerage_cents: Option<i64>,
    /// The percentage of each one of `landlord_ids`, in the same order. As it is sent, empty takes them out and
    /// None says nothing of them.
    pub landlord_shares: Option<Vec<Decimal>>,
}

fn refuse<T>(field: &str, message: &str) -> Result<T, UseCaseError> {
    Err(UseCaseError::validation(field, message))
}

impl RentalTerms {
    pub fn parties(&self) -> impl Iterator<Item = (RentalRole, Uuid)> {
        [
            (RentalRole::Landlord, &self.landlord_ids),
            (RentalRole::Tenant, &self.tenant_ids),
            (RentalRole::Guarantor, &self.guarantor_ids),
        ]
        .into_iter()
        .flat_map(|(role, ids)| ids.iter().map(move |id| (role, *id)))
    }

    /// Nobody while the rental has no percentages.
    pub fn shares(&self) -> BTreeMap<Uuid, Decimal> {
        let shares = self.landlord_shares.iter().flatten().copied();
        self.landlord_ids.iter().copied().zip(shares).collect()
    }

    /// The ones saved here, for a correction that says nothing of them: None once they are of other landlords, or
    /// there is no transfer to divide.
    pub fn shares_for(&self, terms: &Self) -> Option<Vec<Decimal>> {
        let saved = self.shares();
        let ids = terms.landlord_ids.iter();
        let kept: Vec<_> = ids.filter_map(|id| saved.get(id).copied()).collect();
        let is_of_the_same = kept.len() == saved.len() && kept.len() == terms.landlord_ids.len();
        (is_of_the_same && terms.is_through_the_broker()).then_some(kept)
    }

    fn is_through_the_broker(&self) -> bool {
        let management = self.management.as_ref();
        management.is_some_and(|one| one.rent_receiver == RentReceiver::Broker)
    }

    pub fn checked(self) -> Result<Self, UseCaseError> {
        self.check_parties()?;
        self.check_dates()?;
        self.check_amounts()?;
        self.check_shares()?;
        let index = text::line("adjustment_index", self.adjustment_index.clone(), 60)?;
        Ok(Self {
            adjustment_index: index,
            ..self
        })
    }

    /// Only two records merged after the rental ended leave the same person as landlord and tenant.
    pub(super) fn has_both_sides(&self) -> bool {
        self.tenant_ids
            .iter()
            .any(|id| self.landlord_ids.contains(id))
    }

    fn check_parties(&self) -> Result<(), UseCaseError> {
        for (field, ids) in [
            ("landlord_ids", &self.landlord_ids),
            ("tenant_ids", &self.tenant_ids),
            ("guarantor_ids", &self.guarantor_ids),
        ] {
            let repeats = |(index, id): (usize, &Uuid)| ids[..index].contains(id);
            if ids.len() > MAX_PARTIES || ids.iter().enumerate().any(repeats) {
                return refuse(field, "Escolha cada pessoa uma vez, no máximo 10.");
            }
        }
        if self.landlord_ids.is_empty() {
            return refuse("landlord_ids", "Escolha o proprietário que aluga.");
        }
        if self.tenant_ids.is_empty() {
            return refuse("tenant_ids", "Escolha o inquilino.");
        }
        if self.has_both_sides() {
            return refuse(
                "tenant_ids",
                "A mesma pessoa não pode ser proprietário e inquilino.",
            );
        }
        let needs_guarantor = self.guarantee == Some(RentalGuarantee::Guarantor);
        match (needs_guarantor, self.guarantor_ids.is_empty()) {
            (true, true) => refuse("guarantor_ids", "Escolha o fiador."),
            (false, false) => refuse("guarantor_ids", "Só a garantia Fiador tem fiador."),
            _ => Ok(()),
        }
    }

    fn check_dates(&self) -> Result<(), UseCaseError> {
        for (field, date) in [
            ("starts_on", Some(self.starts_on)),
            ("ends_on", self.ends_on),
            ("guarantee_ends_on", self.guarantee_ends_on),
            ("next_adjustment_on", self.next_adjustment_on),
        ] {
            if date.is_some_and(|date| !YEARS.contains(&date.year())) {
                return refuse(field, "Informe uma data válida.");
            }
            if date.is_some_and(|date| date < self.starts_on) {
                return refuse(field, "Esta data não pode ser antes do início.");
            }
        }
        let is_vacation = self.kind == RentalKind::Vacation;
        if is_vacation
            && self
                .ends_on
                .is_some_and(|end| !rental_math::fits_a_vacation(self.starts_on, end))
        {
            return refuse("ends_on", "A locação de temporada tem no máximo 90 dias.");
        }
        let has_guarantee = !matches!(self.guarantee, None | Some(RentalGuarantee::None));
        if self.guarantee_ends_on.is_some() && !has_guarantee {
            return refuse("guarantee_ends_on", "Escolha a garantia que tem este fim.");
        }
        if is_vacation && self.next_adjustment_on.is_some() {
            return refuse(
                "next_adjustment_on",
                "A locação de temporada não tem reajuste.",
            );
        }
        if is_vacation && self.adjustment_index.is_some() {
            return refuse(
                "adjustment_index",
                "A locação de temporada não tem reajuste.",
            );
        }
        Ok(())
    }

    fn check_shares(&self) -> Result<(), UseCaseError> {
        const FIELD: &str = "landlord_shares";
        let Some(shares) = &self.landlord_shares else {
            return Ok(());
        };
        if !self.is_through_the_broker() {
            return refuse(
                FIELD,
                "Só há porcentagem de repasse quando o aluguel passa pela sua conta.",
            );
        }
        if shares.len() != self.landlord_ids.len() {
            return refuse(
                FIELD,
                "Informe a porcentagem de todos, ou deixe todas em branco.",
            );
        }
        let sum: Decimal = shares.iter().sum();
        if sum != Decimal::ONE_HUNDRED {
            let sum = sum.normalize().to_string().replace('.', ",");
            let message = format!("As porcentagens precisam somar 100%. Agora somam {sum}%.");
            return refuse(FIELD, &message);
        }
        Ok(())
    }

    /// Empty when it is not an amount.
    fn fee_in_money(&self, fee: RentalFee, rent_cents: i64) -> Option<i64> {
        match fee {
            RentalFee::Amount(cents) => Some(cents),
            RentalFee::Percentage(percentage, base) => {
                let charges = [self.condominium_fee_cents, self.property_tax_cents];
                let charges: i64 = match base {
                    RentalFeeBase::Rent => 0,
                    RentalFeeBase::RentAndCharges => charges.into_iter().flatten().sum(),
                };
                rental_math::monthly_fee(rent_cents + charges, percentage)
            }
        }
    }

    fn check_amounts(&self) -> Result<(), UseCaseError> {
        if !(1..=MAX_CENTS).contains(&self.rent_cents) {
            return refuse("rent_cents", PRICE);
        }
        for (field, cents) in [
            ("condominium_fee_cents", self.condominium_fee_cents),
            ("property_tax_cents", self.property_tax_cents),
            ("brokerage_cents", self.brokerage_cents),
        ] {
            if cents.is_some_and(|cents| !(0..=MAX_CENTS).contains(&cents)) {
                return refuse(field, CHARGE);
            }
        }
        if !(1..=31).contains(&self.due_day) {
            return refuse("due_day", DAY);
        }
        let Some(management) = &self.management else {
            return Ok(());
        };
        match management.fee {
            Some(RentalFee::Amount(cents)) if !(0..=MAX_CENTS).contains(&cents) => {
                return refuse("fee", CHARGE);
            }
            Some(RentalFee::Percentage(_, RentalFeeBase::RentAndCharges))
                if self.condominium_fee_cents.is_none() && self.property_tax_cents.is_none() =>
            {
                return refuse(
                    "fee_base",
                    "Informe o condomínio ou o IPTU para usar esta base.",
                );
            }
            _ => {}
        }
        let fee = management
            .fee
            .map(|fee| self.fee_in_money(fee, self.rent_cents));
        if fee.is_some_and(|cents| cents.is_none_or(|cents| cents > self.rent_cents)) {
            return refuse("fee", "A taxa não pode ser maior que o aluguel.");
        }
        match (management.transfer_day, management.rent_receiver) {
            (Some(_), RentReceiver::Landlord) => refuse(
                "transfer_day",
                "Só há repasse quando o aluguel passa pela sua conta.",
            ),
            (Some(day), _) if !(1..=31).contains(&day) => refuse("transfer_day", DAY),
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adjustment {
    pub id: Uuid,
    pub old_rent_cents: i64,
    pub new_rent_cents: i64,
    /// Empty when the rent was agreed.
    pub percentage: Option<Decimal>,
    pub starts_on: Date,
    /// The date of the next adjustment that an undo brings back.
    pub previous_adjustment_on: Option<Date>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Ending {
    pub ended_on: Date,
    pub reason: Option<String>,
    /// The whole one, and the one in proportion to the time left.
    pub penalty: Option<[i64; 2]>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RentalRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub property_id: Uuid,
    pub action_id: Uuid,
    pub terms: RentalTerms,
    pub term_started_on: Date,
    /// The ones that were not undone, the first to start first.
    pub adjustments: Vec<Adjustment>,
    pub ending: Option<Ending>,
    pub is_renewal_dismissed: bool,
    /// Whether no other one was registered in the property after it.
    pub is_last: bool,
    /// Whether every landlord still owns the property.
    pub is_of_the_owners: bool,
    pub anonymized_parties: i16,
    pub registered_by_member_id: Uuid,
    pub version: i64,
    pub created_at: OffsetDateTime,
    /// When the percentages of the landlords last changed.
    pub shares_set_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RentalState {
    StartsLater,
    InForce,
    /// Still in force, until somebody says whether it was renewed, goes on or ended.
    EndPassed,
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RentalNoticeKind {
    Adjustment,
    GuaranteeEnd,
    End,
    Renewal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RentalNotice {
    pub kind: RentalNoticeKind,
    pub date: Date,
    /// The last day to ask for the renewal in court.
    pub until: Option<Date>,
    pub is_past: bool,
}

/// A rental of a property. One is in force until somebody ends it, whatever its dates say.
#[derive(Clone, PartialEq, Eq)]
pub struct Rental(RentalRecord);

impl Rental {
    /// Whether the person follows it month by month: they manage it, and it is not paid at once.
    pub fn has_new_months(&self) -> bool {
        let terms = &self.0.terms;
        terms.management.is_some() && terms.kind != RentalKind::Vacation
    }

    pub fn new(record: RentalRecord) -> Result<Self, UseCaseError> {
        let terms = record.terms.checked()?;
        if terms.kind == RentalKind::Vacation && terms.ends_on.is_none() {
            return refuse("ends_on", "Informe o fim da locação de temporada.");
        }
        Ok(Self(RentalRecord { terms, ..record }))
    }

    pub fn restore(record: RentalRecord) -> Self {
        Self(record)
    }

    pub fn record(&self) -> &RentalRecord {
        &self.0
    }

    pub fn state(&self, today: Date) -> RentalState {
        let terms = &self.0.terms;
        match terms.ends_on {
            _ if self.0.ending.is_some() => RentalState::Ended,
            _ if terms.starts_on > today => RentalState::StartsLater,
            Some(end) if end < today => RentalState::EndPassed,
            _ => RentalState::InForce,
        }
    }

    /// An adjustment may be recorded before the day it starts, and one that starts after the ending was
    /// never the rent.
    pub fn rent_on(&self, day: Date) -> i64 {
        self.adjusted_rent_on(day)
            .unwrap_or(self.0.terms.rent_cents)
    }

    /// None before the first adjustment.
    pub fn adjusted_rent_on(&self, day: Date) -> Option<i64> {
        let ending = self.0.ending.as_ref();
        let day = ending.map_or(day, |ending| day.min(ending.ended_on));
        let mut started = self.0.adjustments.iter().filter(|one| one.starts_on <= day);
        started.next_back().map(|one| one.new_rent_cents)
    }

    /// In money, by the rent of that day.
    pub fn fee_on(&self, day: Date) -> Option<i64> {
        let terms = &self.0.terms;
        terms.fee_in_money(terms.management.as_ref()?.fee?, self.rent_on(day))
    }

    /// The last dates that already give a notice: of the adjustment and of the guarantee, of the end, and
    /// of the end of a commercial one.
    pub fn noticed_until(today: Date) -> [Date; 3] {
        // A year before 29/02 is 28/02, and a year after it is 28/02 again.
        let renewal = rental_math::plus_months(today, 12) + Duration::DAY;
        [today + NOTICE, today + NOTICE_OF_END, renewal]
    }

    /// By date.
    pub fn notices(&self, today: Date) -> Vec<RentalNotice> {
        if self.0.ending.is_some() {
            return Vec::new();
        }
        let terms = &self.0.terms;
        let window = terms.ends_on.map(rental_math::renewal_window);
        let may_renew = terms.kind == RentalKind::Commercial && !self.0.is_renewal_dismissed;
        let renewal = window.filter(|[_, until]| may_renew && today <= *until);
        let within =
            |date: Option<Date>, notice: Duration| date.filter(|date| *date <= today + notice);
        let mut notices: Vec<_> = [
            (
                RentalNoticeKind::Adjustment,
                within(terms.next_adjustment_on, NOTICE),
                None,
            ),
            (
                RentalNoticeKind::GuaranteeEnd,
                within(terms.guarantee_ends_on, NOTICE),
                None,
            ),
            (
                RentalNoticeKind::End,
                within(terms.ends_on, NOTICE_OF_END),
                None,
            ),
            (
                RentalNoticeKind::Renewal,
                within(renewal.map(|[from, _]| from), Duration::ZERO),
                renewal.map(|[_, until]| until),
            ),
        ]
        .into_iter()
        .filter_map(|(kind, date, until)| {
            date.map(|date| RentalNotice {
                kind,
                date,
                until,
                is_past: date < today,
            })
        })
        .collect();
        notices.sort_by_key(|notice| notice.date);
        notices
    }
}

/// Its text and its parties never go to a log.
impl fmt::Debug for Rental {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Rental({}, ..)", self.0.id)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const TODAY: Date = date!(2027 - 06 - 15);

    pub(super) fn terms() -> RentalTerms {
        RentalTerms {
            kind: RentalKind::Residential,
            landlord_ids: vec![Uuid::now_v7()],
            tenant_ids: vec![Uuid::now_v7()],
            guarantor_ids: vec![],
            starts_on: date!(2027 - 01 - 01),
            ends_on: Some(date!(2029 - 06 - 30)),
            rent_cents: 250_000,
            condominium_fee_cents: None,
            property_tax_cents: None,
            due_day: 5,
            guarantee: None,
            guarantee_ends_on: None,
            adjustment_index: None,
            next_adjustment_on: None,
            management: None,
            brokerage_cents: None,
            landlord_shares: None,
        }
    }

    pub(super) fn rental(terms: RentalTerms) -> Result<Rental, UseCaseError> {
        Rental::new(RentalRecord {
            id: Uuid::now_v7(),
            workspace_id: Uuid::now_v7(),
            property_id: Uuid::now_v7(),
            action_id: Uuid::now_v7(),
            term_started_on: terms.starts_on,
            terms,
            adjustments: vec![],
            ending: None,
            is_renewal_dismissed: false,
            is_last: true,
            is_of_the_owners: true,
            anonymized_parties: 0,
            registered_by_member_id: Uuid::now_v7(),
            version: 1,
            created_at: OffsetDateTime::UNIX_EPOCH,
            shares_set_at: None,
        })
    }

    fn managed(rent_receiver: RentReceiver, fee: Option<RentalFee>) -> Option<Management> {
        Some(Management {
            rent_receiver,
            fee,
            transfer_day: None,
        })
    }

    fn divided(shares: &[i64]) -> RentalTerms {
        RentalTerms {
            landlord_ids: shares.iter().map(|_| Uuid::now_v7()).collect(),
            management: managed(RentReceiver::Broker, None),
            landlord_shares: Some(shares.iter().copied().map(Decimal::from).collect()),
            ..terms()
        }
    }

    #[test]
    fn the_percentages_are_of_every_landlord_and_make_100() {
        assert!(rental(divided(&[60, 40])).is_ok());
        assert!(rental(divided(&[100, 0])).is_ok());
        for wrong in [
            divided(&[60, 30]),
            divided(&[60, 50]),
            RentalTerms {
                landlord_shares: Some(vec![Decimal::ONE_HUNDRED]),
                ..divided(&[60, 40])
            },
            RentalTerms {
                management: managed(RentReceiver::Landlord, None),
                ..divided(&[60, 40])
            },
            RentalTerms {
                management: None,
                ..divided(&[60, 40])
            },
        ] {
            let error = rental(wrong).err().unwrap();
            let UseCaseError::Validation { field, .. } = error else {
                panic!("{error:?}");
            };
            assert_eq!(field.as_deref(), Some("landlord_shares"));
        }
    }

    #[test]
    fn a_correction_that_says_nothing_keeps_the_percentages_only_of_the_same_landlords() {
        let saved = divided(&[60, 40]);
        let [first, second] = [saved.landlord_ids[0], saved.landlord_ids[1]];
        let of = |landlord_ids: Vec<Uuid>| RentalTerms {
            landlord_ids,
            landlord_shares: None,
            ..saved.clone()
        };
        let turned = Some(vec![Decimal::from(40), Decimal::from(60)]);
        assert_eq!(saved.shares_for(&of(vec![second, first])), turned);
        assert_eq!(saved.shares_for(&of(vec![first])), None);
        let other = Uuid::now_v7();
        assert_eq!(saved.shares_for(&of(vec![first, other])), None);
        assert_eq!(saved.shares_for(&of(vec![first, second, other])), None);
        let direct = RentalTerms {
            management: managed(RentReceiver::Landlord, None),
            ..of(vec![first, second])
        };
        assert_eq!(saved.shares_for(&direct), None);
        assert_eq!(terms().shares_for(&of(vec![first, second])), None);
    }

    fn field(change: impl FnOnce(&mut RentalTerms)) -> String {
        let mut changed = terms();
        change(&mut changed);
        let error = rental(changed).err().unwrap();
        error.body().error.field.unwrap()
    }

    #[test]
    fn what_does_not_fit_is_refused_in_its_field() {
        let id = Uuid::now_v7();
        type Change = Box<dyn FnOnce(&mut RentalTerms)>;
        let refused: Vec<(&str, Change)> = vec![
            ("landlord_ids", Box::new(|terms| terms.landlord_ids.clear())),
            (
                "landlord_ids",
                Box::new(move |terms| terms.landlord_ids = vec![id, id]),
            ),
            (
                "landlord_ids",
                Box::new(|terms| terms.landlord_ids = (0..11).map(|_| Uuid::now_v7()).collect()),
            ),
            ("tenant_ids", Box::new(|terms| terms.tenant_ids.clear())),
            (
                "tenant_ids",
                Box::new(|terms| terms.tenant_ids = terms.landlord_ids.clone()),
            ),
            (
                "guarantor_ids",
                Box::new(|terms| terms.guarantee = Some(RentalGuarantee::Guarantor)),
            ),
            (
                "guarantor_ids",
                Box::new(move |terms| terms.guarantor_ids = vec![id]),
            ),
            (
                "starts_on",
                Box::new(|terms| terms.starts_on = date!(1026 - 01 - 01)),
            ),
            (
                "ends_on",
                Box::new(|terms| terms.ends_on = Some(date!(2026 - 12 - 31))),
            ),
            (
                "guarantee_ends_on",
                Box::new(|terms| terms.guarantee_ends_on = terms.ends_on),
            ),
            (
                "next_adjustment_on",
                Box::new(|terms| terms.next_adjustment_on = Some(date!(2026 - 12 - 31))),
            ),
            ("rent_cents", Box::new(|terms| terms.rent_cents = 0)),
            (
                "condominium_fee_cents",
                Box::new(|terms| terms.condominium_fee_cents = Some(-1)),
            ),
            (
                "brokerage_cents",
                Box::new(|terms| terms.brokerage_cents = Some(MAX_CENTS + 1)),
            ),
            ("due_day", Box::new(|terms| terms.due_day = 32)),
            (
                "fee",
                Box::new(|terms| {
                    terms.management = managed(RentReceiver::Broker, Some(RentalFee::Amount(-1)));
                }),
            ),
            (
                "fee_base",
                Box::new(|terms| {
                    let fee = RentalFee::Percentage(Decimal::TEN, RentalFeeBase::RentAndCharges);
                    terms.management = managed(RentReceiver::Broker, Some(fee));
                }),
            ),
        ];
        for (expected, change) in refused {
            assert_eq!(field(change), expected);
        }
    }

    #[test]
    fn a_vacation_has_an_end_within_90_days_and_no_adjustment() {
        let vacation = RentalTerms {
            kind: RentalKind::Vacation,
            ends_on: Some(date!(2027 - 03 - 31)),
            ..terms()
        };
        assert!(rental(vacation.clone()).is_ok());
        for (expected, changed) in [
            (
                "ends_on",
                RentalTerms {
                    ends_on: Some(date!(2027 - 04 - 01)),
                    ..vacation.clone()
                },
            ),
            (
                "ends_on",
                RentalTerms {
                    ends_on: None,
                    ..vacation.clone()
                },
            ),
            (
                "next_adjustment_on",
                RentalTerms {
                    next_adjustment_on: Some(TODAY),
                    ..vacation.clone()
                },
            ),
            (
                "adjustment_index",
                RentalTerms {
                    adjustment_index: Some("IPCA".into()),
                    ..vacation
                },
            ),
        ] {
            let error = rental(changed).err().unwrap();
            assert_eq!(error.body().error.field.unwrap(), expected);
        }
    }

    #[test]
    fn the_day_of_the_transfer_is_only_of_a_rent_that_the_broker_receives() {
        for (rent_receiver, day, is_valid) in [
            (RentReceiver::Broker, Some(10), true),
            (RentReceiver::Broker, None, true),
            (RentReceiver::Broker, Some(0), false),
            (RentReceiver::Landlord, None, true),
            (RentReceiver::Landlord, Some(10), false),
        ] {
            let management = Some(Management {
                rent_receiver,
                fee: None,
                transfer_day: day,
            });
            let saved = rental(RentalTerms {
                management,
                ..terms()
            });
            assert_eq!(saved.is_ok(), is_valid, "{rent_receiver:?} {day:?}");
        }
    }

    #[test]
    fn the_fee_is_of_the_rent_of_the_day() {
        let fee = |base| Some(RentalFee::Percentage(Decimal::TEN, base));
        let with = |base| RentalTerms {
            condominium_fee_cents: Some(48_000),
            management: managed(RentReceiver::Landlord, fee(base)),
            ..terms()
        };
        for (base, cents) in [
            (RentalFeeBase::Rent, 25_000),
            (RentalFeeBase::RentAndCharges, 29_800),
        ] {
            let saved = rental(with(base)).unwrap();
            assert_eq!(saved.fee_on(TODAY), Some(cents));
        }
        let mut record = rental(with(RentalFeeBase::Rent)).unwrap().record().clone();
        record.adjustments = vec![Adjustment {
            id: Uuid::now_v7(),
            old_rent_cents: 250_000,
            new_rent_cents: 262_050,
            percentage: None,
            starts_on: date!(2028 - 01 - 01),
            previous_adjustment_on: None,
        }];
        let adjusted = Rental::restore(record);
        assert_eq!(adjusted.rent_on(date!(2027 - 12 - 31)), 250_000);
        assert_eq!(adjusted.rent_on(date!(2028 - 01 - 01)), 262_050);
        assert_eq!(adjusted.fee_on(date!(2028 - 01 - 01)), Some(26_205));
        assert_eq!(rental(terms()).unwrap().fee_on(TODAY), None);

        // Ended before the adjustment: neither the rent nor the fee ever was the new one.
        let ended = Rental::restore(RentalRecord {
            ending: Some(Ending {
                ended_on: date!(2027 - 12 - 15),
                reason: None,
                penalty: None,
            }),
            ..adjusted.record().clone()
        });
        let later = date!(2028 - 02 - 01);
        assert_eq!(ended.rent_on(later), 250_000);
        assert_eq!(ended.fee_on(later), Some(25_000));
    }

    #[test]
    fn a_rental_stays_in_force_after_its_end_until_it_is_ended() {
        let saved = rental(terms()).unwrap();
        for (today, state) in [
            (date!(2026 - 12 - 31), RentalState::StartsLater),
            (date!(2027 - 01 - 01), RentalState::InForce),
            (date!(2029 - 06 - 30), RentalState::InForce),
            (date!(2029 - 07 - 01), RentalState::EndPassed),
        ] {
            assert_eq!(saved.state(today), state, "{today}");
        }
        let ending = Some(Ending {
            ended_on: TODAY,
            reason: None,
            penalty: None,
        });
        let ended = Rental::restore(RentalRecord {
            ending,
            ..saved.record().clone()
        });
        assert_eq!(ended.state(TODAY), RentalState::Ended);
        assert!(ended.notices(date!(2030 - 01 - 01)).is_empty());
    }

    #[test]
    fn each_notice_starts_on_its_day_and_stays() {
        let saved = rental(RentalTerms {
            kind: RentalKind::Commercial,
            guarantee: Some(RentalGuarantee::RentInsurance),
            guarantee_ends_on: Some(date!(2028 - 02 - 29)),
            next_adjustment_on: Some(date!(2028 - 01 - 31)),
            ..terms()
        })
        .unwrap();
        let kinds = |today| {
            let notices = saved.notices(today).into_iter();
            notices
                .map(|notice| (notice.kind, notice.is_past))
                .collect::<Vec<_>>()
        };
        use RentalNoticeKind::{Adjustment, End, GuaranteeEnd, Renewal};
        assert!(kinds(date!(2027 - 12 - 31)).is_empty());
        assert_eq!(kinds(date!(2028 - 01 - 01)), [(Adjustment, false)]);
        assert_eq!(kinds(date!(2028 - 01 - 29)), [(Adjustment, false)]);
        assert_eq!(
            kinds(date!(2028 - 01 - 30)),
            [(Adjustment, false), (GuaranteeEnd, false)]
        );
        assert_eq!(kinds(date!(2028 - 06 - 29)).len(), 2);
        assert_eq!(kinds(date!(2028 - 06 - 30))[2], (Renewal, false));
        assert_eq!(kinds(date!(2028 - 12 - 30))[2], (Renewal, true));
        assert_eq!(kinds(date!(2028 - 12 - 31)).len(), 2);
        assert_eq!(kinds(date!(2029 - 04 - 30)).len(), 2);
        assert_eq!(kinds(date!(2029 - 05 - 01))[2], (End, false));
        assert_eq!(kinds(date!(2029 - 08 - 01))[2], (End, true));

        let dismissed = Rental::restore(RentalRecord {
            is_renewal_dismissed: true,
            ..saved.record().clone()
        });
        assert_eq!(dismissed.notices(date!(2028 - 06 - 30)).len(), 2);
    }
    #[test]
    fn every_notice_is_inside_the_dates_that_are_searched() {
        for (kind, ends_on, first_day) in [
            (
                RentalKind::Commercial,
                date!(2028 - 02 - 29),
                date!(2027 - 02 - 28),
            ),
            (
                RentalKind::Commercial,
                date!(2028 - 03 - 31),
                date!(2027 - 03 - 31),
            ),
            (
                RentalKind::Residential,
                date!(2028 - 02 - 29),
                date!(2027 - 12 - 31),
            ),
        ] {
            let saved = rental(RentalTerms {
                kind,
                ends_on: Some(ends_on),
                ..terms()
            })
            .unwrap();
            let [_, end, renewal] = Rental::noticed_until(first_day);
            let until = match kind {
                RentalKind::Commercial => renewal,
                _ => end,
            };
            assert_eq!(saved.notices(first_day).len(), 1, "{ends_on}");
            assert!(saved.notices(first_day - Duration::DAY).is_empty());
            assert!(ends_on <= until, "{ends_on}");
        }
    }
}
