//! One month of a rental: what it is worth by the contract, and what was paid, earned and passed on.

mod account;
mod changes;

use std::borrow::Cow;
use std::{fmt, iter};

use shared_kernel::UseCaseError;
use time::macros::format_description;
use time::{Date, Duration, Weekday};
use uuid::Uuid;

pub use account::{MonthPick, MonthSums};
pub use changes::{MonthAction, MonthChange};

use super::rental::{Rental, RentalFee, RentalTerms};
use crate::enterprise::value_objects::rental_math::{monthly_fee, plus_months, proportion};
use crate::enterprise::value_objects::{ChargePayer, ChargedMonth, RentReceiver, RentalFeeBase};

/// The calendar month in which the property was used, kept as its first day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RentalMonth(Date);

impl RentalMonth {
    pub fn of(day: Date) -> Self {
        Self(day.replace_day(1).unwrap_or(day))
    }

    /// Written as `2027-01`.
    pub fn parse(value: &str) -> Option<Self> {
        let first_day = format!("{value}-01");
        let first_day =
            Date::parse(&first_day, format_description!("[year]-[month]-[day]")).ok()?;
        (value.len() == 7).then_some(Self(first_day))
    }

    pub fn first_day(self) -> Date {
        self.0
    }

    fn following(self) -> Self {
        Self(plus_months(self.0, 1))
    }

    pub fn days_count(self) -> i64 {
        self.length().into()
    }

    fn length(self) -> u8 {
        self.0.month().length(self.0.year())
    }

    /// The last one when the month is shorter.
    fn day(self, day: i16) -> Date {
        let day = u8::try_from(day).unwrap_or(1).clamp(1, self.length());
        self.0.replace_day(day).unwrap_or(self.0)
    }

    fn days(self) -> impl Iterator<Item = Date> {
        (1..=i16::from(self.length())).map(move |day| self.day(day))
    }
}

/// `{}` as the API writes it, and `{:#}` as a person reads it.
impl fmt::Display for RentalMonth {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month) = (self.0.year(), u8::from(self.0.month()));
        match formatter.alternate() {
            true => write!(formatter, "{month:02}/{year:04}"),
            false => write!(formatter, "{year:04}-{month:02}"),
        }
    }
}

/// What is asked once, when the control of the months is turned on, because the contract does not say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthControl {
    pub first_month: RentalMonth,
    pub charged_month: ChargedMonth,
    /// Empty while the contract has no such amount.
    pub condominium_fee: Option<ChargePayer>,
    pub property_tax: Option<ChargePayer>,
}

/// Before the current one. Further back, each reading would calculate hundreds of months.
const MONTHS_BACK: i32 = 120;

impl MonthControl {
    /// Names, for the audit.
    pub fn changed_fields(&self, after: &Self) -> Vec<&'static str> {
        [
            ("first_month", self.first_month != after.first_month),
            ("charged_month", self.charged_month != after.charged_month),
            (
                "condominium_fee",
                self.condominium_fee != after.condominium_fee,
            ),
            ("property_tax", self.property_tax != after.property_tax),
        ]
        .into_iter()
        .filter_map(|(field, is_changed)| is_changed.then_some(field))
        .collect()
    }
}

/// Why a month does not take a change. Each one has a name for the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthRefusal {
    MonthChanged,
    PersonErased,
    ReceiptReturned,
    /// In the rental, which fixes the month that the due date charges.
    HasRecords,
    /// In the month, which cannot be dismissed.
    MonthHasRecords,
}

/// The first and the last month that may be chosen to start from. The one already chosen stays valid.
pub fn first_month_bounds(
    rental: &Rental,
    ledger: Option<&MonthLedger>,
    today: Date,
) -> [RentalMonth; 2] {
    let record = rental.record();
    let start = RentalMonth::of(record.terms.starts_on);
    let current = RentalMonth::of(today);
    let limit = RentalMonth(plus_months(current.0, -MONTHS_BACK));
    let chosen = ledger.map_or(limit, |ledger| ledger.control.first_month);
    let earliest = start.max(limit.min(chosen));
    let coming = current.following().max(start);
    let last = record.ending.as_ref().map_or(coming, |ending| {
        coming.min(RentalMonth::of(ending.ended_on))
    });
    // After it, the history of a stored month would be hidden.
    let stored = ledger.and_then(|ledger| ledger.stored.first());
    let latest = stored.map_or(last, |sheet| last.min(sheet.month));
    [earliest, latest.max(earliest)]
}

/// The caller holds the property.
pub fn check_control(
    rental: &Rental,
    before: Option<&MonthLedger>,
    after: &MonthControl,
    today: Date,
) -> Result<Option<MonthRefusal>, UseCaseError> {
    let terms = &rental.record().terms;
    if !rental.has_new_months() {
        return Err(UseCaseError::Refused(
            "O controle mês a mês é só para locação que você administra e que não é temporada."
                .into(),
        ));
    }
    let is_moved = |ledger: &&MonthLedger| ledger.control.charged_month != after.charged_month;
    if before
        .filter(is_moved)
        .is_some_and(|ledger| ledger.has_records)
    {
        return Ok(Some(MonthRefusal::HasRecords));
    }
    let [earliest, latest] = first_month_bounds(rental, before, today);
    if !(earliest..=latest).contains(&after.first_month) {
        let message = format!("Escolha um mês de {earliest:#} a {latest:#}.");
        return Err(UseCaseError::validation("first_month", &message));
    }
    for (field, agreed, payer, missing) in [
        (
            "condominium_fee",
            terms.condominium_fee_cents,
            after.condominium_fee,
            "Escolha quem paga o condomínio.",
        ),
        (
            "property_tax",
            terms.property_tax_cents,
            after.property_tax,
            "Escolha quem paga o IPTU.",
        ),
    ] {
        match (agreed, payer) {
            (Some(_), None) => return Err(UseCaseError::validation(field, missing)),
            (None, Some(_)) => {
                let message = "O contrato não tem este valor.";
                return Err(UseCaseError::validation(field, message));
            }
            _ => {}
        }
    }
    Ok(None)
}

/// From the first month of the control to the next one, or to the one of the ending, and the stored ones
/// wherever they are. The oldest first.
pub fn rental_months(
    rental: &Rental,
    control: &MonthControl,
    stored: &[RentalMonth],
    today: Date,
) -> Vec<RentalMonth> {
    let record = rental.record();
    let mut months = stored.to_vec();
    if rental.has_new_months() {
        let coming = RentalMonth::of(today).following();
        let last = record.ending.as_ref().map_or(coming, |ending| {
            coming.min(RentalMonth::of(ending.ended_on))
        });
        let first = control
            .first_month
            .max(RentalMonth::of(record.terms.starts_on));
        let from_the_first = iter::successors(Some(first), |month| Some(month.following()));
        months.extend(from_the_first.take_while(|month| *month <= last));
    }
    months.sort_unstable();
    months.dedup();
    months
}

/// Days in a row of the month with the same rent, which is the one of a whole month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthPart {
    pub days: i64,
    pub rent_cents: i64,
}

/// Only the days in force.
pub fn month_parts(rental: &Rental, month: RentalMonth) -> Vec<MonthPart> {
    let record = rental.record();
    let ended_on = record.ending.as_ref().map(|ending| ending.ended_on);
    let mut parts: Vec<MonthPart> = Vec::new();
    for day in month.days() {
        if day < record.terms.starts_on || ended_on.is_some_and(|ended_on| day > ended_on) {
            continue;
        }
        let rent_cents = rental.rent_on(day);
        match parts.last_mut() {
            Some(part) if part.rent_cents == rent_cents => part.days += 1,
            _ => parts.push(MonthPart {
                days: 1,
                rent_cents,
            }),
        }
    }
    parts
}

/// The condominium fee and the property tax are empty when they do not come with the rent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthAmounts {
    pub rent_cents: i64,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax_cents: Option<i64>,
    pub fee_cents: i64,
}

/// The part of an amount of the contract that is of the days in force.
fn of_the_days(rental: &Rental, month: RentalMonth, cents: Option<i64>) -> Option<i64> {
    let parts = month_parts(rental, month);
    let days: i64 = parts.iter().map(|part| part.days).sum();
    cents.map(|cents| proportion(cents, days, month.days_count()))
}

impl MonthAmounts {
    /// Of a month that was not stored, and what a stored one is compared with.
    pub fn by_contract(rental: &Rental, control: &MonthControl, month: RentalMonth) -> Self {
        let terms = &rental.record().terms;
        let parts = month_parts(rental, month);
        let of_each_day: i64 = parts.iter().map(|part| part.days * part.rent_cents).sum();
        let with_rent = |cents: Option<i64>, payer: Option<ChargePayer>| {
            let cents = cents.filter(|_| payer == Some(ChargePayer::WithRent));
            of_the_days(rental, month, cents)
        };
        let without_fee = Self {
            rent_cents: proportion(of_each_day, 1, month.days_count()),
            condominium_fee_cents: with_rent(terms.condominium_fee_cents, control.condominium_fee),
            property_tax_cents: with_rent(terms.property_tax_cents, control.property_tax),
            fee_cents: 0,
        };
        Self {
            fee_cents: without_fee.fee_by_contract(rental, month),
            ..without_fee
        }
    }

    /// What the contract gives over these amounts, up to the rent: also what to propose when somebody
    /// changes them.
    pub fn fee_by_contract(&self, rental: &Rental, month: RentalMonth) -> i64 {
        let terms = &rental.record().terms;
        let fee_cents = match terms.management.as_ref().and_then(|terms| terms.fee) {
            None => 0,
            Some(RentalFee::Amount(cents)) => cents,
            Some(RentalFee::Percentage(percentage, base)) => {
                // Paid directly by the tenant, they enter the base too.
                let charges = [
                    (self.condominium_fee_cents, terms.condominium_fee_cents),
                    (self.property_tax_cents, terms.property_tax_cents),
                ]
                .map(|(own, agreed)| own.or_else(|| of_the_days(rental, month, agreed)));
                let charges: i64 = match base {
                    RentalFeeBase::Rent => 0,
                    RentalFeeBase::RentAndCharges => charges.into_iter().flatten().sum(),
                };
                monthly_fee(self.rent_cents + charges, percentage).unwrap_or(self.rent_cents)
            }
        };
        fee_cents.min(self.rent_cents)
    }

    /// What the tenant owes. The fee is a part of it, and never adds to it.
    pub fn total_cents(&self) -> i64 {
        let charges = [self.condominium_fee_cents, self.property_tax_cents];
        self.rent_cents + charges.into_iter().flatten().sum::<i64>()
    }
}

/// Never before the rental starts.
pub fn due_on(terms: &RentalTerms, charged: ChargedMonth, month: RentalMonth) -> Date {
    let due_in = match charged {
        ChargedMonth::Previous => month.following(),
        ChargedMonth::Current => month,
    };
    due_in.day(terms.due_day).max(terms.starts_on)
}

/// One due on a Saturday or a Sunday may be paid until the Monday. Holidays are not known.
fn late_from(due_on: Date) -> Date {
    let days = match due_on.weekday() {
        Weekday::Saturday => 3,
        Weekday::Sunday => 2,
        _ => 1,
    };
    due_on + Duration::days(days)
}

/// Counted from the due date, also when it was on a weekend.
pub fn days_late(due_on: Date, today: Date) -> i64 {
    match today >= late_from(due_on) {
        true => (today - due_on).whole_days(),
        false => 0,
    }
}

/// The first day of transfer of the contract on or after the due date, or the day of a later receipt.
fn transfer_on(due_on: Date, received_on: Date, transfer_day: i16) -> Date {
    let month = RentalMonth::of(due_on);
    let same_month = month.day(transfer_day);
    let first = match same_month < due_on {
        true => month.following().day(transfer_day),
        false => same_month,
    };
    first.max(received_on)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Receipt {
    pub id: Uuid,
    pub received_on: Date,
    pub amount_cents: i64,
    pub late_charges_cents: i64,
}

/// The records of a month that were not removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonthRecords {
    pub receipts: Vec<Receipt>,
    pub returned_cents: i64,
    pub deducted_cents: i64,
    pub transferred_cents: i64,
    /// One by one, without the ones to somebody who was anonymized.
    pub transfers: Vec<(Uuid, i64)>,
    /// Without the brokerage, which has a total of its own.
    pub administration_fee_cents: i64,
    pub brokerage_fee_cents: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthSituation {
    Due,
    Late,
    Paid,
    Dismissed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthBalance {
    pub missing_cents: i64,
    /// Paid above the month, and not returned yet.
    pub excess_cents: i64,
    /// The part of the fee that follows what was paid until now.
    pub earned_fee_cents: i64,
    /// Always zero when the tenant pays the landlord, as `advanced_cents`.
    pub to_transfer_cents: i64,
    pub advanced_cents: i64,
    /// Always zero when the rent passes through the broker, who keeps the fee from it.
    pub fee_to_receive_cents: i64,
}

/// What a month is worth and what was recorded in it. Nothing of its answers is ever stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthAccount {
    pub amounts: MonthAmounts,
    pub rent_receiver: RentReceiver,
    pub is_dismissed: bool,
    pub records: MonthRecords,
}

impl MonthAccount {
    fn owed_cents(&self) -> i64 {
        match self.is_dismissed {
            true => 0,
            false => self.amounts.total_cents(),
        }
    }

    fn paid_cents(&self) -> i64 {
        let received: i64 = self
            .records
            .receipts
            .iter()
            .map(|one| one.amount_cents)
            .sum();
        received - self.records.returned_cents
    }

    /// Always over all that was paid: receipt by receipt it would leave a cent over.
    fn earned_fee_cents(&self, paid_cents: i64) -> i64 {
        let owed = self.owed_cents();
        proportion(self.amounts.fee_cents, paid_cents.min(owed), owed)
    }

    /// Before what was deducted and transferred.
    fn for_the_landlord(&self, paid_cents: i64, late_charges_cents: i64) -> i64 {
        paid_cents.min(self.owed_cents()) + late_charges_cents - self.earned_fee_cents(paid_cents)
    }

    pub fn balance(&self) -> MonthBalance {
        let (owed, paid) = (self.owed_cents(), self.paid_cents());
        let records = &self.records;
        let earned = self.earned_fee_cents(paid);
        let late_charges = records.receipts.iter().map(|one| one.late_charges_cents);
        let of_the_landlord = self.for_the_landlord(paid, late_charges.sum());
        let (transfer, fee_to_receive) = match self.rent_receiver {
            RentReceiver::Broker => (
                of_the_landlord - records.deducted_cents - records.transferred_cents,
                0,
            ),
            RentReceiver::Landlord => (0, earned - records.administration_fee_cents),
        };
        MonthBalance {
            missing_cents: (owed - paid).max(0),
            excess_cents: (paid - owed).max(0),
            earned_fee_cents: earned,
            to_transfer_cents: transfer.max(0),
            advanced_cents: (-transfer).max(0),
            fee_to_receive_cents: fee_to_receive.max(0),
        }
    }

    pub fn situation(&self, due_on: Date, today: Date) -> MonthSituation {
        let is_missing = self.paid_cents() < self.owed_cents();
        // One that is worth nothing is paid only when something was received.
        let has_what_to_pay = self.owed_cents() > 0 || !self.records.receipts.is_empty();
        match self.is_dismissed {
            true => MonthSituation::Dismissed,
            false if is_missing && days_late(due_on, today) > 0 => MonthSituation::Late,
            false if !is_missing && has_what_to_pay => MonthSituation::Paid,
            false => MonthSituation::Due,
        }
    }

    /// The day of the oldest receipt that was not all passed on. What was deducted and transferred pays the
    /// oldest first. Empty without a day in the contract, or with nothing to transfer.
    pub fn next_transfer_on(&self, due_on: Date, transfer_day: Option<i16>) -> Option<Date> {
        let transfer_day = transfer_day?;
        if self.balance().to_transfer_cents == 0 {
            return None;
        }
        let passed_on = self.records.deducted_cents + self.records.transferred_cents;
        let mut receipts = self.records.receipts.clone();
        receipts.sort_by_key(|receipt| receipt.received_on);
        let (mut received, mut late_charges) = (0, 0);
        let oldest = receipts.iter().find(|receipt| {
            received += receipt.amount_cents;
            late_charges += receipt.late_charges_cents;
            let paid = received.min(self.paid_cents());
            self.for_the_landlord(paid, late_charges) > passed_on
        })?;
        Some(transfer_on(due_on, oldest.received_on, transfer_day))
    }
}

/// A month as it is read, stored or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthSheet {
    pub month: RentalMonth,
    /// 0 while nothing was recorded in it.
    pub version: i64,
    pub account: MonthAccount,
    pub due_on: Date,
    pub transfer_day: Option<i16>,
    /// What the contract gave when the month was stored, or when somebody last chose its amounts: one agreed
    /// only for it is not a change of the contract.
    pub seen: MonthAmounts,
    /// What the contract asks by now, only in a rental that ended and when it is less than the amounts kept:
    /// somebody has to choose one of them. Filled by `MonthLedger::sheets`.
    pub less_after_end: Option<MonthAmounts>,
}

impl MonthSheet {
    /// None in a rental that the person does not manage any more, which has only the stored ones.
    fn not_stored(rental: &Rental, control: &MonthControl, month: RentalMonth) -> Option<Self> {
        let terms = &rental.record().terms;
        let management = terms.management.as_ref()?;
        let amounts = MonthAmounts::by_contract(rental, control, month);
        Some(Self {
            month,
            version: 0,
            account: MonthAccount {
                amounts,
                rent_receiver: management.rent_receiver,
                is_dismissed: false,
                records: MonthRecords::default(),
            },
            due_on: due_on(terms, control.charged_month, month),
            transfer_day: management.transfer_day,
            seen: amounts,
            less_after_end: None,
        })
    }

    fn checked_after_end(self, rental: &Rental, control: &MonthControl) -> Self {
        let kept = self.account.amounts.total_cents();
        let has_ended = rental.record().ending.is_some();
        let now = has_ended.then(|| self.by_contract(rental, control));
        Self {
            less_after_end: now.flatten().filter(|now| now.total_cents() < kept),
            ..self
        }
    }

    pub fn is_to_check(&self) -> bool {
        self.less_after_end.is_some()
    }

    /// The account of what is surely owed: while a month is to be checked, only what the contract still asks.
    fn surely_owed(&self) -> Cow<'_, MonthAccount> {
        match self.less_after_end {
            None => Cow::Borrowed(&self.account),
            Some(amounts) => Cow::Owned(MonthAccount {
                amounts,
                ..self.account.clone()
            }),
        }
    }

    /// Late only while something is missing also by the contract of a rental that ended.
    pub fn situation(&self, today: Date) -> MonthSituation {
        match self.account.situation(self.due_on, today) {
            MonthSituation::Late if self.surely_owed().balance().missing_cents == 0 => {
                MonthSituation::Due
            }
            situation => situation,
        }
    }

    /// What the month would be, only when the contract changed after it was recorded.
    pub fn by_contract(&self, rental: &Rental, control: &MonthControl) -> Option<MonthAmounts> {
        let is_open = rental.record().terms.management.is_some() && !self.account.is_dismissed;
        let now = MonthAmounts::by_contract(rental, control, self.month);
        (is_open && now != self.seen && now != self.account.amounts).then_some(now)
    }

    /// How the rent was made, while it is the one of the contract. Empty for a whole month with one rent.
    pub fn parts(&self, rental: &Rental, control: &MonthControl) -> Vec<MonthPart> {
        let by_contract = MonthAmounts::by_contract(rental, control, self.month);
        let parts = month_parts(rental, self.month);
        let is_whole = matches!(parts.as_slice(), [part] if part.days == self.month.days_count());
        match is_whole || by_contract.rent_cents != self.account.amounts.rent_cents {
            true => vec![],
            false => parts,
        }
    }
}

/// The control of a rental, and everything that was recorded in its months.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthLedger {
    pub control: MonthControl,
    /// The oldest first.
    pub stored: Vec<MonthSheet>,
    /// In every month and in both ways of the money.
    pub brokerage_paid_cents: i64,
    /// Without the removed ones.
    pub has_records: bool,
}

impl MonthLedger {
    /// Every month of the rental, the oldest first. One worth nothing exists only when it was stored.
    pub fn sheets(&self, rental: &Rental, today: Date) -> Vec<MonthSheet> {
        let stored: Vec<_> = self.stored.iter().map(|sheet| sheet.month).collect();
        let sheet = |month: RentalMonth| {
            let ours = self.stored.iter().find(|sheet| sheet.month == month);
            let ours = ours.map(|sheet| sheet.clone().checked_after_end(rental, &self.control));
            ours.or_else(|| {
                MonthSheet::not_stored(rental, &self.control, month)
                    .filter(|sheet| sheet.account.amounts.total_cents() > 0)
            })
        };
        rental_months(rental, &self.control, &stored, today)
            .into_iter()
            .filter_map(sheet)
            .collect()
    }

    /// What is missing in the whole rental, and how much of it may be recorded in this month. None without
    /// one in the contract.
    pub fn brokerage(&self, rental: &Rental, account: &MonthAccount) -> Option<[i64; 2]> {
        let total = rental.record().terms.brokerage_cents?;
        let fits = match account.rent_receiver {
            RentReceiver::Broker => account.balance().to_transfer_cents,
            RentReceiver::Landlord => i64::MAX,
        };
        Some(brokerage_left(total, self.brokerage_paid_cents, fits))
    }
}

/// What is missing of the brokerage in the whole rental, and how much of it fits in what a month has to
/// transfer.
pub fn brokerage_left(total_cents: i64, paid_cents: i64, to_transfer_cents: i64) -> [i64; 2] {
    let missing = (total_cents - paid_cents).max(0);
    [missing, missing.min(to_transfer_cents)]
}

#[cfg(test)]
mod tests;
