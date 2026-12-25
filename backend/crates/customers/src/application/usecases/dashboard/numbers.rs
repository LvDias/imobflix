use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::queries::{Group, Measure, NumberQuery, Numbers, Total};

pub struct CustomerNumbersUseCase {
    number_query: Arc<dyn NumberQuery>,
}

impl CustomerNumbersUseCase {
    pub fn new(number_query: Arc<dyn NumberQuery>) -> Self {
        Self { number_query }
    }

    pub async fn handle(&self, actor: &Actor, measure: Measure) -> Result<Numbers, UseCaseError> {
        // Before the scope: in an individual account the scope alone opens everything.
        actor.require("customer:read")?;
        let numbers = self.number_query.numbers(actor.into(), measure).await?;
        let months = match measure {
            Measure::ClosedDealsByMonth(period)
            | Measure::LostDealsByMonth(period)
            | Measure::ContactsByMonth(period) => period.months(),
            Measure::OpenDealsByStage
            | Measure::LostDealsByReason(_)
            | Measure::ContactsBySource(_) => return Ok(numbers),
        };
        let first_month = numbers.groups.iter().map(|group| group.key.clone()).min();
        let mut found: HashMap<String, Total> = numbers
            .groups
            .into_iter()
            .map(|group| (group.key, group.total))
            .collect();
        let groups = months.into_iter().map(|key| Group {
            total: found.remove(&key).unwrap_or_default(),
            name: None,
            key,
        });
        Ok(Numbers {
            groups: groups.collect(),
            undated: numbers.undated,
            first_month,
        })
    }
}
