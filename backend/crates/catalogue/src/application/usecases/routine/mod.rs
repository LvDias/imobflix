use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use crate::application::door::CatalogueDoor;
use crate::application::ports::BrokerDirectory;
use crate::application::repositories::traits::{Ending, RequestRepository};

/// The routine of criterion 29. It runs with the catalogue off too, so its door is made without that switch.
pub struct EndRequests {
    pub door: CatalogueDoor,
    pub brokers: Arc<dyn BrokerDirectory>,
    pub requests: Arc<dyn RequestRepository>,
}

impl EndRequests {
    /// How many it ended. Each step may be repeated, by this server or by another one at the same instant, and a
    /// question that fails ends nothing.
    pub async fn round(&self) -> Result<u64, UseCaseError> {
        let started = clock::now();
        let mut ended = self.requests.end(Ending::PastDate, started).await?;
        let accounts: Vec<Uuid> = self.requests.live_accounts().await?.into_iter().collect();
        if accounts.is_empty() {
            return Ok(ended);
        }
        let numbers = self.brokers.access_epochs(&accounts).await?;
        ended += self
            .requests
            .end(Ending::OldNumbers(&numbers), clock::now())
            .await?;
        let inside: BTreeSet<Uuid> = {
            let brokers = self.door.taking_part().await?;
            brokers.iter().map(|broker| broker.workspace_id).collect()
        };
        let mut out = accounts;
        out.retain(|account| !inside.contains(account));
        if !out.is_empty() {
            let ending = Ending::Accounts(&out, started);
            ended += self.requests.end(ending, clock::now()).await?;
        }
        Ok(ended)
    }
}
