use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use super::{BookRecord, BookRecordData};
use crate::enterprise::value_objects::{Amount, Month};

pub type AccountBalance = BookRecord<AccountBalanceData>;
pub type AccountMove = BookRecord<AccountMoveData>;

#[derive(Clone, PartialEq, Eq)]
pub struct AccountBalanceData {
    pub account_id: Uuid,
    pub date: Date,
    pub amount_cents: i64,
}

impl BookRecordData for AccountBalanceData {
    fn validated(self) -> Result<Self, UseCaseError> {
        if !Month::YEARS.contains(&self.date.year()) {
            return Err(UseCaseError::validation("date", "Informe uma data válida."));
        }
        if !(-Amount::MAX_CENTS..=Amount::MAX_CENTS).contains(&self.amount_cents) {
            return Err(UseCaseError::validation(
                "amount",
                "Este valor passa do limite.",
            ));
        }
        Ok(self)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct AccountMoveData {
    pub from_account_id: Uuid,
    pub to_account_id: Uuid,
    pub date: Date,
    pub amount: Amount,
}

impl BookRecordData for AccountMoveData {
    fn validated(self) -> Result<Self, UseCaseError> {
        if self.from_account_id == self.to_account_id {
            return Err(UseCaseError::validation(
                "receiver",
                "Escolha duas contas diferentes.",
            ));
        }
        if !Month::YEARS.contains(&self.date.year()) {
            return Err(UseCaseError::validation("date", "Informe uma data válida."));
        }
        Ok(self)
    }
}

/// What came in and went out of an account after the day of a typed balance. None of them has a sign.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccountMovement {
    pub entries_in: i64,
    pub entries_out: i64,
    pub invoices: i64,
    pub moves_in: i64,
    pub moves_out: i64,
}

impl AccountMovement {
    pub fn after(&self, balance_cents: i64) -> i64 {
        balance_cents + self.entries_in + self.moves_in
            - self.entries_out
            - self.moves_out
            - self.invoices
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::test_support::cents;

    #[test]
    fn a_balance_may_be_negative_and_what_passes_the_limits_is_refused_on_the_field() {
        for (day, amount_cents, field) in [
            (date!(2026 - 01 - 10), -99_999_999_999, None),
            (date!(2026 - 01 - 10), 0, None),
            (date!(2026 - 01 - 10), 100_000_000_000, Some("amount")),
            (date!(2026 - 01 - 10), i64::MIN, Some("amount")),
            (date!(1899 - 12 - 31), 0, Some("date")),
        ] {
            let data = AccountBalanceData {
                account_id: Uuid::now_v7(),
                date: day,
                amount_cents,
            };
            let refused = AccountBalance::new(Uuid::now_v7(), Uuid::now_v7(), data)
                .err()
                .and_then(|error| error.body().error.field);
            assert_eq!(refused.as_deref(), field, "{day} {amount_cents}");
        }
    }

    #[test]
    fn a_movement_needs_two_accounts() {
        let [first, second] = [Uuid::now_v7(), Uuid::now_v7()];
        for (to_account_id, field) in [(second, None), (first, Some("receiver"))] {
            let data = AccountMoveData {
                from_account_id: first,
                to_account_id,
                date: date!(2026 - 01 - 10),
                amount: cents(1),
            };
            let refused = AccountMove::new(Uuid::now_v7(), Uuid::now_v7(), data)
                .err()
                .and_then(|error| error.body().error.field);
            assert_eq!(refused.as_deref(), field);
        }
    }

    #[test]
    fn what_comes_in_adds_and_what_goes_out_takes() {
        let movement = AccountMovement {
            entries_in: 1_000,
            entries_out: 200,
            invoices: 30,
            moves_in: 4,
            moves_out: 5_000,
        };
        assert_eq!(movement.after(100), -4_126);
        assert_eq!(AccountMovement::default().after(-7), -7);
    }
}
