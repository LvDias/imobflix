use shared_kernel::UseCaseError;
use time::Date;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct BillingDay(u8);

impl BillingDay {
    pub fn new(field: &str, day: i64) -> Result<Self, UseCaseError> {
        u8::try_from(day)
            .ok()
            .filter(|day| (1..=31).contains(day))
            .map(Self)
            .ok_or_else(|| UseCaseError::validation(field, "Informe um dia de 1 a 31."))
    }

    pub fn of(date: Date) -> Self {
        Self(date.day())
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_1_to_31_and_refuses_the_rest_on_the_field() {
        for day in [1, 28, 31] {
            assert_eq!(
                i64::from(BillingDay::new("due_day", day).unwrap().get()),
                day
            );
        }
        for day in [-1, 0, 32, 257, i64::MAX] {
            let error = BillingDay::new("due_day", day).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("due_day"));
        }
    }
}
