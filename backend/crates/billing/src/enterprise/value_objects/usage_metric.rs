use shared_kernel::UseCaseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageMetric {
    PublishedProperties,
    ReceivedLeads,
}

impl UsageMetric {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PublishedProperties => "published_properties",
            Self::ReceivedLeads => "received_leads",
        }
    }

    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        match value {
            "published_properties" => Ok(Self::PublishedProperties),
            "received_leads" => Ok(Self::ReceivedLeads),
            _ => Err(UseCaseError::Internal("unknown usage metric".into())),
        }
    }
}
