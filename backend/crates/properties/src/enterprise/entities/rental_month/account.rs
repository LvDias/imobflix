//! The months of every rental of an account together: the page, its sums and the notices.

use time::Date;

use super::{MonthSheet, MonthSituation, RentalMonth};
use crate::enterprise::entities::rental::Rental;
use crate::enterprise::value_objects::RentReceiver;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthPick {
    DueIn(RentalMonth),
    /// Of every month, as the next ones: an old delay would be hidden otherwise.
    Late,
    ToTransfer,
    /// Earned in the months that the tenant pays to the landlord, and not received yet.
    FeeToReceive,
    /// Of a rental that ended, with more kept than the contract asks by now.
    ToCheck,
    /// Only of rentals that the person still manages.
    LateNotice,
    /// From the day of the transfer on, and never without one in the contract.
    TransferNotice,
}

impl MonthPick {
    /// The day that puts it in order, when it is one of them.
    pub fn day_of(self, rental: &Rental, sheet: &MonthSheet, today: Date) -> Option<Date> {
        let is_managed = rental.record().terms.management.is_some();
        let is_picked = match self {
            Self::DueIn(month) => RentalMonth::of(sheet.due_on) == month,
            Self::Late => sheet.is_late(today),
            Self::ToTransfer => sheet.account.balance().to_transfer_cents > 0,
            Self::FeeToReceive => sheet.account.balance().fee_to_receive_cents > 0,
            Self::ToCheck => sheet.is_to_check(),
            Self::LateNotice => is_managed && sheet.is_late(today),
            Self::TransferNotice => {
                let transfer_on = sheet
                    .account
                    .next_transfer_on(sheet.due_on, sheet.transfer_day);
                return transfer_on.filter(|day| is_managed && *day <= today);
            }
        };
        is_picked.then_some(sheet.due_on)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthSums {
    pub last_due_month: RentalMonth,
    /// Of the month chosen, and the others of every month.
    pub to_receive_cents: i64,
    pub late_cents: i64,
    /// Never reduced by what was advanced: the money of one landlord does not pay another. None when no
    /// month passes through the broker.
    pub to_transfer_cents: Option<i64>,
    pub advanced_cents: i64,
    pub excess_cents: i64,
    /// Only what was already earned. None when no month is paid to the landlord.
    pub fee_to_receive_cents: Option<i64>,
    pub due_count: i64,
    pub late_count: i64,
    pub to_transfer_count: i64,
    pub fee_to_receive_count: i64,
    pub to_check_count: i64,
}

impl MonthSums {
    pub fn of(
        sheets: impl IntoIterator<Item = MonthSheet>,
        due_month: RentalMonth,
        today: Date,
    ) -> Self {
        let mut sums = Self {
            last_due_month: RentalMonth::of(today),
            to_receive_cents: 0,
            late_cents: 0,
            to_transfer_cents: None,
            advanced_cents: 0,
            excess_cents: 0,
            fee_to_receive_cents: None,
            due_count: 0,
            late_count: 0,
            to_transfer_count: 0,
            fee_to_receive_count: 0,
            to_check_count: 0,
        };
        for sheet in sheets {
            let (due_in, balance) = (RentalMonth::of(sheet.due_on), sheet.account.balance());
            sums.last_due_month = sums.last_due_month.max(due_in);
            if due_in == due_month {
                sums.due_count += 1;
                sums.to_receive_cents += sheet.to_receive_cents();
            }
            sums.late_count += i64::from(sheet.is_late(today));
            sums.late_cents += sheet.late_cents(today);
            sums.to_check_count += i64::from(sheet.is_to_check());
            match sheet.account.rent_receiver {
                RentReceiver::Broker => {
                    let before = sums.to_transfer_cents.unwrap_or(0);
                    sums.to_transfer_cents = Some(before + balance.to_transfer_cents);
                    sums.to_transfer_count += i64::from(balance.to_transfer_cents > 0);
                    sums.advanced_cents += balance.advanced_cents;
                    sums.excess_cents += balance.excess_cents;
                }
                RentReceiver::Landlord => {
                    let before = sums.fee_to_receive_cents.unwrap_or(0);
                    sums.fee_to_receive_cents = Some(before + balance.fee_to_receive_cents);
                    sums.fee_to_receive_count += i64::from(balance.fee_to_receive_cents > 0);
                }
            }
        }
        sums
    }
}

impl MonthSheet {
    pub fn is_late(&self, today: Date) -> bool {
        self.situation(today) == MonthSituation::Late
    }

    /// What this month puts in the sum of the late ones, and 0 while it is not late.
    pub fn late_cents(&self, today: Date) -> i64 {
        match self.is_late(today) {
            true => self.to_receive_cents(),
            false => 0,
        }
    }

    /// Only the fee when the tenant pays the landlord: the rent never reaches the broker.
    fn to_receive_cents(&self) -> i64 {
        let account = self.surely_owed();
        match account.rent_receiver {
            RentReceiver::Broker => account.balance().missing_cents,
            RentReceiver::Landlord if account.is_dismissed => 0,
            RentReceiver::Landlord => {
                (account.amounts.fee_cents - account.records.administration_fee_cents).max(0)
            }
        }
    }
}
