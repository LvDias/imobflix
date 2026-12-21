use time::OffsetDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketingConsent {
    pub version: String,
    pub granted_at: OffsetDateTime,
}
