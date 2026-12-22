use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub scope: &'static str,
    pub max: usize,
    pub window: Duration,
}

#[async_trait]
pub trait Limits: Send + Sync {
    async fn reserve(&self, limits: &[(Limit, &str)]) -> Result<(), UseCaseError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiteFormLimits {
    pub per_ip: Limit,
    pub per_form: Limit,
    pub per_whatsapp: Limit,
}

impl Default for SiteFormLimits {
    fn default() -> Self {
        Self {
            per_ip: Limit {
                scope: "customers.site_leads_per_ip",
                max: 5,
                window: Duration::HOUR,
            },
            per_form: Limit {
                scope: "customers.site_leads_per_form",
                max: 200,
                window: Duration::DAY,
            },
            per_whatsapp: Limit {
                scope: "customers.site_leads_per_whatsapp",
                max: 3,
                window: Duration::DAY,
            },
        }
    }
}
