use std::fmt;

use shared_kernel::UseCaseError;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Amount(i64);

impl Amount {
    pub const MAX_CENTS: i64 = 99_999_999_999;

    pub fn new(field: &str, cents: i64) -> Result<Self, UseCaseError> {
        if cents < 1 {
            return Err(UseCaseError::validation(
                field,
                "Informe um valor maior que zero.",
            ));
        }
        if cents > Self::MAX_CENTS {
            return Err(UseCaseError::validation(
                field,
                "Este valor passa do limite.",
            ));
        }
        Ok(Self(cents))
    }

    pub fn cents(self) -> i64 {
        self.0
    }

    pub fn split(self, parts: u16) -> Result<Vec<Self>, UseCaseError> {
        let count = i64::from(parts);
        if count == 0 || self.0 < count {
            return Err(UseCaseError::validation(
                "installments",
                "O valor é baixo demais para este número de parcelas.",
            ));
        }
        let part = self.0 / count;
        let first = part + self.0 % count;
        Ok((0..count)
            .map(|index| Self(if index == 0 { first } else { part }))
            .collect())
    }
}

impl fmt::Debug for Amount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Amount(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amount(cents: i64) -> Amount {
        Amount::new("amount", cents).unwrap()
    }

    #[test]
    fn accepts_one_cent_up_to_the_limit_and_refuses_the_rest_on_the_field() {
        assert_eq!(amount(1).cents(), 1);
        assert_eq!(amount(Amount::MAX_CENTS).cents(), 99_999_999_999);
        for cents in [i64::MIN, -1, 0, 100_000_000_000, i64::MAX] {
            let error = Amount::new("amount", cents).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("amount"), "{cents}");
        }
    }

    #[test]
    fn split_leaves_the_leftover_cents_in_the_first_part_and_loses_none() {
        for (cents, parts, expected) in [
            (100_000, 3, vec![33_334, 33_333, 33_333]),
            (1_000_000, 3, vec![333_334, 333_333, 333_333]),
            (10_000, 4, vec![2_500; 4]),
            (119, 60, [vec![60], vec![1; 59]].concat()),
            (2, 2, vec![1, 1]),
            (7, 1, vec![7]),
        ] {
            let split: Vec<i64> = amount(cents)
                .split(parts)
                .unwrap()
                .into_iter()
                .map(Amount::cents)
                .collect();
            assert_eq!(split.iter().sum::<i64>(), cents);
            assert_eq!(split, expected);
        }
    }

    #[test]
    fn split_refuses_less_than_one_cent_per_part() {
        for (cents, parts) in [(2, 3), (1, 2), (119, 120), (5, 0)] {
            let error = amount(cents).split(parts).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("installments"));
        }
    }

    #[test]
    fn debug_hides_the_value() {
        assert_eq!(format!("{:?}", amount(98_765)), "Amount(..)");
    }
}
