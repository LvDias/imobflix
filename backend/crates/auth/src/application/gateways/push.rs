use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use time::Duration;

/// As the browser gives it. The address and the two keys are only of that browser.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSubscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    /// Or nobody knows: what may have arrived is never sent again.
    Sent,
    Later,
    /// The browser gave it up, for good.
    Gone,
    Refused,
}

#[async_trait]
pub trait PushGateway: Send + Sync {
    /// What the browser asks for to accept notices of this server only.
    fn public_key(&self) -> &str;

    /// Only an address of a known push service, with keys that may be of a browser.
    fn accepts(&self, subscription: &PushSubscription) -> bool;

    async fn send(
        &self,
        subscription: &PushSubscription,
        text: &str,
        time_to_live: Duration,
    ) -> PushOutcome;
}
