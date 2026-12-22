use shared_kernel::UseCaseError;

use super::{BookRecord, BookRecordData};
use crate::enterprise::value_objects::{Amount, Month};

pub type OpeningBalance = BookRecord<OpeningBalanceData>;

#[derive(Clone, PartialEq, Eq)]
pub struct OpeningBalanceData {
    pub year: i32,
    pub amount_cents: i64,
}

impl BookRecordData for OpeningBalanceData {
    fn validated(self) -> Result<Self, UseCaseError> {
        if !Month::YEARS.contains(&self.year) {
            return Err(UseCaseError::validation("year", "Informe um ano válido."));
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

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn accepts_negative_and_zero_and_refuses_what_passes_the_limits_on_the_field() {
        for (year, amount_cents, field) in [
            (2025, 0, None),
            (1900, -99_999_999_999, None),
            (2199, 99_999_999_999, None),
            (1899, 0, Some("year")),
            (2200, 0, Some("year")),
            (2025, -100_000_000_000, Some("amount")),
            (2025, 100_000_000_000, Some("amount")),
            (2025, i64::MIN, Some("amount")),
        ] {
            let data = OpeningBalanceData { year, amount_cents };
            let refused = OpeningBalance::new(Uuid::now_v7(), Uuid::now_v7(), data)
                .err()
                .and_then(|error| error.body().error.field);
            assert_eq!(refused.as_deref(), field, "{year} {amount_cents}");
        }
    }
}
