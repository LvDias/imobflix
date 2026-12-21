use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::enterprise::value_objects::Phone;

pub const WHATSAPP_REFUSED: &str = "whatsapp_refused";
pub const WHATSAPP_NUMBER_UNREACHABLE: &str = "whatsapp_number_unreachable";
pub const WHATSAPP_OUTCOME_UNKNOWN: &str = "whatsapp_outcome_unknown";

#[async_trait]
pub trait WhatsAppGateway: Send + Sync {
    async fn send_code(&self, phone: &Phone, code: &str) -> Result<(), UseCaseError>;
}
