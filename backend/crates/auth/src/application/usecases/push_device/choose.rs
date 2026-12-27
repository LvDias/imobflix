use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use super::context;
use crate::application::gateways::{PushGateway, PushSubscription};
use crate::application::ports::{HashPurpose, Secrets};
use crate::application::repositories::traits::PushDeviceRepository;

/// Turns on, turns off and shows the notices of the browser that asks.
pub struct ChoosePushDeviceUseCase {
    pub devices: Arc<dyn PushDeviceRepository>,
    pub gateway: Arc<dyn PushGateway>,
    pub secrets: Arc<dyn Secrets>,
}

impl ChoosePushDeviceUseCase {
    pub async fn is_on(&self, user: &SignedInUser) -> Result<bool, UseCaseError> {
        self.devices.exists(user.session_id).await
    }

    pub async fn turn_on(
        &self,
        user: &SignedInUser,
        subscription: &PushSubscription,
    ) -> Result<(), UseCaseError> {
        if !self.gateway.accepts(subscription) {
            return Err(UseCaseError::validation(
                "endpoint",
                "Este navegador usa um serviço de avisos que o Imobflix não conhece.",
            ));
        }
        let content = serde_json::to_string(subscription)
            .map_err(|_| UseCaseError::Internal("push subscription was not written".into()))?;
        let encrypted = self.secrets.encrypt(&context(user.session_id), &content)?;
        let hash = self
            .secrets
            .hash(HashPurpose::Token("push_device"), &subscription.endpoint);
        self.devices
            .save(user, &encrypted, &hash, clock::now())
            .await
    }

    pub async fn turn_off(&self, user: &SignedInUser) -> Result<(), UseCaseError> {
        self.devices.delete(user.session_id).await
    }
}
