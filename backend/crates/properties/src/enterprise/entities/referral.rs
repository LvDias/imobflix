use shared_kernel::UseCaseError;

use crate::enterprise::value_objects::{Status, text};

pub const MAX_REFERRAL_TEXT: usize = 500;

/// The status of the property says it, unless somebody marked the referral as not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferralState {
    InProgress,
    Succeeded,
    NotAdvanced,
    Invalid,
}

impl ReferralState {
    pub fn of(status: Status, is_invalid: bool) -> Self {
        match status {
            _ if is_invalid => Self::Invalid,
            Status::Sold | Status::Rented => Self::Succeeded,
            Status::OffMarket => Self::NotAdvanced,
            _ => Self::InProgress,
        }
    }
}

pub fn referral_note(value: Option<String>) -> Result<Option<String>, UseCaseError> {
    text::paragraph("note", value, MAX_REFERRAL_TEXT)
}

/// `missing` is what to say when it is empty.
pub fn referral_reason(value: Option<String>, missing: &str) -> Result<String, UseCaseError> {
    text::paragraph("reason", value, MAX_REFERRAL_TEXT)?
        .ok_or_else(|| UseCaseError::validation("reason", missing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_says_the_state_and_not_valid_comes_first() {
        for (status, expected) in [
            (Status::Available, ReferralState::InProgress),
            (Status::Reserved, ReferralState::InProgress),
            (Status::Sold, ReferralState::Succeeded),
            (Status::Rented, ReferralState::Succeeded),
            (Status::OffMarket, ReferralState::NotAdvanced),
        ] {
            assert_eq!(ReferralState::of(status, false), expected);
            assert_eq!(ReferralState::of(status, true), ReferralState::Invalid);
        }
    }

    #[test]
    fn a_note_may_be_empty_a_reason_may_not_and_neither_passes_500_characters() {
        let long = "é".repeat(MAX_REFERRAL_TEXT + 1);
        assert_eq!(referral_note(Some(" ".into())).unwrap(), None);
        assert_eq!(referral_reason(Some(" ok ".into()), "x").unwrap(), "ok");
        for (error, field) in [
            (referral_note(Some(long.clone())).unwrap_err(), "note"),
            (referral_reason(Some(long), "x").unwrap_err(), "reason"),
            (
                referral_reason(Some(" ".into()), "x").unwrap_err(),
                "reason",
            ),
        ] {
            assert_eq!(error.status(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }
}
