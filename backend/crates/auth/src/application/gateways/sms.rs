use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::enterprise::value_objects::Phone;

#[async_trait]
pub trait SmsGateway: Send + Sync {
    async fn send_code(&self, phone: &Phone, code: &str) -> Result<(), UseCaseError>;
}
