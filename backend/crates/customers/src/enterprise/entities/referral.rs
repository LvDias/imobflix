use shared_kernel::UseCaseError;

use crate::enterprise::value_objects::text;

pub const MAX_REFERRAL_TEXT: usize = 500;

/// Worked out from the deals of who was referred, unless somebody marked it as not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferralState {
    Received,
    InProgress,
    Succeeded,
    NotAdvanced,
    Invalid,
}

impl ReferralState {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "received" => Some(Self::Received),
            "in_progress" => Some(Self::InProgress),
            "succeeded" => Some(Self::Succeeded),
            "not_advanced" => Some(Self::NotAdvanced),
            "invalid" => Some(Self::Invalid),
            _ => None,
        }
    }
}

pub fn referral_note(value: Option<String>) -> Result<Option<String>, UseCaseError> {
    text::paragraph("note", value, MAX_REFERRAL_TEXT)
}

pub fn referral_reason(value: Option<String>) -> Result<Option<String>, UseCaseError> {
    text::paragraph("reason", value, MAX_REFERRAL_TEXT)
}

pub fn required_reason(value: Option<String>) -> Result<String, UseCaseError> {
    referral_reason(value)?.ok_or_else(|| UseCaseError::validation("reason", "Conte o motivo."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_may_be_empty_a_reason_may_not_and_neither_passes_500_characters() {
        assert_eq!(referral_note(Some(" ".into())).unwrap(), None);
        assert_eq!(required_reason(Some(" ok ".into())).unwrap(), "ok");
        let most = "é".repeat(MAX_REFERRAL_TEXT);
        assert_eq!(
            referral_note(Some(most.clone())).unwrap(),
            Some(most.clone())
        );
        let refused = [
            (referral_note(Some(format!("{most}é"))).unwrap_err(), "note"),
            (required_reason(None).unwrap_err(), "reason"),
            (required_reason(Some(" ".into())).unwrap_err(), "reason"),
            (
                required_reason(Some(format!("{most}é"))).unwrap_err(),
                "reason",
            ),
        ];
        for (error, field) in refused {
            assert_eq!(error.status(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }
}
