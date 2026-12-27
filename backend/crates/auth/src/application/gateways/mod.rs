mod email;
mod fakes;
mod sms;
mod whatsapp;

pub use email::{EMAIL_QUOTA_OVER, EmailGateway, EmailMessage};
pub use fakes::{InMemoryEmailGateway, InMemorySmsGateway, InMemoryWhatsAppGateway};
pub use sms::SmsGateway;
pub use whatsapp::{
    WHATSAPP_NUMBER_UNREACHABLE, WHATSAPP_OUTCOME_UNKNOWN, WHATSAPP_REFUSED, WhatsAppGateway,
};
