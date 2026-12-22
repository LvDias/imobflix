use shared_kernel::UseCaseError;
use time::OffsetDateTime;

pub const MARKETING_CONSENT_VERSION: &str = "0.1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketingConsent {
    pub version: String,
    pub granted_at: OffsetDateTime,
}

impl MarketingConsent {
    pub fn check_version(shown: &str) -> Result<(), UseCaseError> {
        if shown == MARKETING_CONSENT_VERSION {
            return Ok(());
        }
        Err(UseCaseError::validation(
            "marketing_consent",
            "O texto desta autorização mudou. Atualize a página e leia de novo.",
        ))
    }
}
