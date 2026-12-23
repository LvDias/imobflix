use shared_kernel::UseCaseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldDays(i16);

impl HoldDays {
    pub const DEFAULT: Self = Self(90);

    pub fn parse(days: i64) -> Result<Self, UseCaseError> {
        i16::try_from(days)
            .ok()
            .filter(|days| (1..=180).contains(days))
            .map(Self)
            .ok_or_else(|| {
                UseCaseError::validation("hold_days", "Informe um prazo de 1 a 180 dias.")
            })
    }

    pub fn days(self) -> i16 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deadline_goes_from_1_to_180_days() {
        for days in [1, 90, 180] {
            assert_eq!(i64::from(HoldDays::parse(days).unwrap().days()), days);
        }
        for days in [i64::MIN, -1, 0, 181, 65_626] {
            let error = HoldDays::parse(days).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("hold_days"), "{days}");
        }
    }
}
