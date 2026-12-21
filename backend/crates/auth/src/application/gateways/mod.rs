mod email;
mod fakes;
mod sms;
mod whatsapp;

pub use email::{EmailGateway, EmailMessage};
pub use fakes::{InMemoryEmailGateway, InMemorySmsGateway, InMemoryWhatsAppGateway};
pub use sms::SmsGateway;
pub use whatsapp::WhatsAppGateway;
