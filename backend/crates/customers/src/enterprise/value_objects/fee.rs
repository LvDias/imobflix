use std::fmt;

use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::UseCaseError;

const PLACES: u32 = 4;
const ABOVE_THE_VALUE: &str = "Os honorários não podem passar do valor de venda.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct FeePercentage(Decimal);

impl FeePercentage {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        let is_plain = value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.');
        let percentage = Decimal::from_str_exact(value)
            .ok()
            .filter(|percentage| is_plain && percentage.normalize().scale() <= PLACES)
            .ok_or_else(|| {
                UseCaseError::validation("fee", "Use até 4 casas decimais, como 2,6.")
            })?;
        if percentage > Decimal::ONE_HUNDRED {
            return Err(UseCaseError::validation("fee", ABOVE_THE_VALUE));
        }
        Ok(Self(percentage))
    }

    pub fn restore(percentage: Decimal) -> Self {
        Self(percentage)
    }

    pub fn decimal(self) -> Decimal {
        self.0
    }
}

impl fmt::Display for FeePercentage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:.4}", self.0)
    }
}

impl fmt::Debug for FeePercentage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("FeePercentage(..)")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fee {
    Amount(i64),
    Percentage(FeePercentage),
}

impl Fee {
    pub fn cents(self, value_cents: Option<i64>) -> Option<i64> {
        match self {
            Self::Amount(cents) => Some(cents),
            Self::Percentage(FeePercentage(percentage)) => Decimal::from(value_cents?)
                .checked_mul(percentage)?
                .checked_div(Decimal::ONE_HUNDRED)?
                .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
                .try_into()
                .ok(),
        }
    }

    pub fn percentage(self, value_cents: Option<i64>) -> Option<FeePercentage> {
        match self {
            Self::Percentage(percentage) => Some(percentage),
            Self::Amount(cents) => Decimal::from(cents)
                .checked_mul(Decimal::ONE_HUNDRED)?
                .checked_div(Decimal::from(value_cents?))
                .map(|percentage| {
                    percentage
                        .round_dp_with_strategy(PLACES, RoundingStrategy::MidpointAwayFromZero)
                })
                .map(FeePercentage),
        }
    }

    pub fn within(self, value_cents: Option<i64>) -> Result<(), UseCaseError> {
        match (self, value_cents) {
            (Self::Amount(cents), Some(value)) if cents > value => {
                Err(UseCaseError::validation("fee", ABOVE_THE_VALUE))
            }
            _ => Ok(()),
        }
    }
}

impl fmt::Debug for Fee {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Fee(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn percentage(value: &str) -> Fee {
        Fee::Percentage(FeePercentage::parse(value).unwrap())
    }

    #[test]
    fn the_one_typed_gives_the_other_rounded_half_up() {
        for (typed, value, cents) in [
            ("2.6", 35_000_000, 910_000),
            ("2.5", 123_460, 3_087),
            ("0", 35_000_000, 0),
            ("100", i64::MAX, i64::MAX),
            ("33.3333", 1, 0),
            ("50", 1, 1),
        ] {
            assert_eq!(percentage(typed).cents(Some(value)), Some(cents), "{typed}");
        }
        for (cents, value, expected) in [
            (1_000_000, 33_333_333, "3.0000"),
            (910_000, 35_000_000, "2.6000"),
            (0, 1, "0.0000"),
            (1, 2_000_000, "0.0001"),
            (1, 2_000_001, "0.0000"),
            (i64::MAX, i64::MAX, "100.0000"),
        ] {
            let calculated = Fee::Amount(cents).percentage(Some(value)).unwrap();
            assert_eq!(calculated.to_string(), expected);
        }
        assert!(percentage("2.6").cents(None).is_none());
        assert!(Fee::Amount(1).percentage(None).is_none());
        assert!(Fee::Amount(1).percentage(Some(0)).is_none());
        assert_eq!(
            percentage("2.60000").percentage(None),
            Some(FeePercentage::parse("2.6").unwrap())
        );
    }

    #[test]
    fn it_never_passes_the_sale_value_and_has_up_to_four_places() {
        for value in ["", "-1", "2,6", "1e1", "+1", "1_0", "2.60001", "100.0001"] {
            let error = FeePercentage::parse(value).unwrap_err();
            assert_eq!(
                error.body().error.field.as_deref(),
                Some("fee"),
                "{value:?}"
            );
        }
        assert!(Fee::Amount(100).within(Some(100)).is_ok());
        assert!(Fee::Amount(100).within(None).is_ok());
        assert!(Fee::Amount(101).within(Some(100)).is_err());
        assert!(percentage("100").within(Some(0)).is_ok());
    }
}
