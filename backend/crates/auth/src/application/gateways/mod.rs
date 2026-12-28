mod email;
mod fakes;
mod push;
mod sms;
mod whatsapp;

pub use email::{EMAIL_QUOTA_OVER, EmailGateway, EmailMessage};
pub use fakes::{
    InMemoryEmailGateway, InMemoryPushGateway, InMemorySmsGateway, InMemoryWhatsAppGateway,
};
pub use push::{PushGateway, PushOutcome, PushSubscription};
pub use sms::SmsGateway;
pub use whatsapp::{
    WHATSAPP_NUMBER_UNREACHABLE, WHATSAPP_OUTCOME_UNKNOWN, WHATSAPP_REFUSED, WhatsAppGateway,
};
