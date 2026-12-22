use std::fmt;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::UseCaseError;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MonthlyRate(Decimal);

impl MonthlyRate {
    const MAX_SCALE: u32 = 4;

    pub fn new(field: &str, percentage: Decimal) -> Result<Self, UseCaseError> {
        let percentage = percentage.normalize();
        if percentage.scale() > Self::MAX_SCALE
            || percentage < Decimal::ZERO
            || percentage > Decimal::ONE_HUNDRED
        {
            return Err(Self::invalid(field));
        }
        Ok(Self(percentage))
    }

    pub fn parse(field: &str, value: &str) -> Result<Self, UseCaseError> {
        let is_plain = value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.');
        let percentage = Decimal::from_str_exact(value).map_err(|_| Self::invalid(field))?;
        if !is_plain {
            return Err(Self::invalid(field));
        }
        Self::new(field, percentage)
    }

    pub fn percentage(self) -> Decimal {
        self.0
    }

    pub fn present_value(self, installment: i64, remaining: u16) -> i64 {
        let factor = Decimal::ONE + self.fraction();
        let mut value = Decimal::from(installment);
        let mut sum = Decimal::ZERO;
        for _ in 0..remaining {
            value /= factor;
            sum += value;
        }
        whole_cents(sum)
    }

    pub fn fraction(self) -> Decimal {
        self.0 / Decimal::ONE_HUNDRED
    }

    fn invalid(field: &str) -> UseCaseError {
        UseCaseError::validation(
            field,
            "Informe uma taxa de 0 a 100%, com até 4 casas decimais.",
        )
    }
}

pub fn interest_on(cents: i64, fraction: Decimal) -> i64 {
    whole_cents(Decimal::from(cents) * fraction)
}

fn whole_cents(value: Decimal) -> i64 {
    value
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
        .unwrap_or(i64::MAX)
}

impl fmt::Display for MonthlyRate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl fmt::Debug for MonthlyRate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("MonthlyRate(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::Amount;

    #[test]
    fn keeps_the_exact_decimal_and_answers_it_as_text() {
        for (value, expected) in [
            ("1.5", "1.5"),
            ("12.50", "12.5"),
            ("0", "0"),
            ("0.0001", "0.0001"),
            ("100.00000", "100"),
        ] {
            let rate = MonthlyRate::parse("monthly_rate", value).unwrap();
            assert_eq!(rate.to_string(), expected);
        }
    }

    #[test]
    fn refuses_what_is_not_a_percentage_from_0_to_100_with_4_places() {
        for value in [
            "", "-1", "100.0001", "0.00001", "1,5", "1e1", "1_0", "+1", "abc",
        ] {
            let error = MonthlyRate::parse("monthly_rate", value)
                .unwrap_err()
                .body()
                .error;
            assert_eq!(error.field.as_deref(), Some("monthly_rate"), "{value}");
        }
    }

    #[test]
    fn interest_is_rounded_to_the_cent_half_up() {
        for (rate, cents, expected) in [
            ("12.5", 95_000, 11_875),
            ("0.5", 100, 1),
            ("0.49", 100, 0),
            ("0", 95_000, 0),
            ("100", Amount::MAX_CENTS, Amount::MAX_CENTS),
        ] {
            let rate = MonthlyRate::parse("monthly_rate", rate).unwrap();
            assert_eq!(interest_on(cents, rate.fraction()), expected, "{rate}");
        }
    }

    #[test]
    fn present_value_stays_exact_at_the_limits() {
        let value = |rate, installment, remaining| {
            MonthlyRate::parse("monthly_rate", rate)
                .unwrap()
                .present_value(installment, remaining)
        };
        assert_eq!(value("10", 11_000, 1), 10_000);
        assert_eq!(value("1.5", 125_000, 18), 1_959_070);
        assert_eq!(value("1.5", 125_000, 0), 0);
        assert_eq!(value("0", Amount::MAX_CENTS, 600), Amount::MAX_CENTS * 600);
        assert_eq!(value("100", Amount::MAX_CENTS, 600), Amount::MAX_CENTS);
    }
}
