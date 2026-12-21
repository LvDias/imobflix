use std::num::NonZeroU32;

use crate::enterprise::value_objects::{Email, RateLimit};

const MILLS_PER_CENT: u64 = 10;
const DEFAULT_UNIT_PRICE_MILLS: NonZeroU32 = match NonZeroU32::new(35) {
    Some(price) => price,
    None => NonZeroU32::MIN,
};

#[derive(Debug, Clone)]
pub struct PhoneCodeBudget {
    pub daily_ceiling_cents: u32,
    pub unit_price_mills: NonZeroU32,
    pub alert_email: Option<Email>,
}

impl Default for PhoneCodeBudget {
    fn default() -> Self {
        Self {
            daily_ceiling_cents: 2_000,
            unit_price_mills: DEFAULT_UNIT_PRICE_MILLS,
            alert_email: None,
        }
    }
}

impl PhoneCodeBudget {
    pub fn daily_sends(&self) -> RateLimit {
        let sends = u64::from(self.daily_ceiling_cents) * MILLS_PER_CENT
            / u64::from(self.unit_price_mills.get());
        RateLimit::daily(
            "phone_codes_sent",
            usize::try_from(sends).unwrap_or(usize::MAX),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ceiling_is_accepted_sends_times_the_unit_price() {
        let sends = |daily_ceiling_cents, unit_price_mills| {
            PhoneCodeBudget {
                daily_ceiling_cents,
                unit_price_mills: NonZeroU32::new(unit_price_mills).unwrap(),
                alert_email: None,
            }
            .daily_sends()
            .max
        };
        assert_eq!(PhoneCodeBudget::default().daily_sends().max, 571);
        assert_eq!(sends(2_000, 1_000), 20);
        assert_eq!(sends(2_000, 30_000), 0);
    }
}
