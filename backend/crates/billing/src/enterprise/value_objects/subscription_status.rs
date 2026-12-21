use shared_kernel::UseCaseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionStatus {
    Active,
}

impl SubscriptionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
        }
    }

    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        match value {
            "active" => Ok(Self::Active),
            _ => Err(UseCaseError::Internal("unknown subscription status".into())),
        }
    }
}
