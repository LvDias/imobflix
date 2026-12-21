use uuid::Uuid;

pub const FREE_PLAN_ID: Uuid = Uuid::from_u128(0x019b4000_0000_7000_8000_000000000010);

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    name: String,
    published_properties_limit: Option<i64>,
    received_leads_limit: Option<i64>,
}

impl Plan {
    pub fn restore(
        name: String,
        published_properties_limit: Option<i64>,
        received_leads_limit: Option<i64>,
    ) -> Self {
        Self {
            name,
            published_properties_limit,
            received_leads_limit,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn published_properties_limit(&self) -> Option<i64> {
        self.published_properties_limit
    }

    pub fn received_leads_limit(&self) -> Option<i64> {
        self.received_leads_limit
    }
}
