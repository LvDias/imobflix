use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Duration;

use super::{
    EmailGateway, EmailMessage, PushGateway, PushOutcome, PushSubscription, SmsGateway,
    WHATSAPP_REFUSED, WhatsAppGateway,
};
use crate::enterprise::value_objects::Phone;

struct Outbox<T> {
    sent: Vec<T>,
    refusing: bool,
}

impl<T> Default for Outbox<T> {
    fn default() -> Self {
        Self {
            sent: Vec::new(),
            refusing: false,
        }
    }
}

fn lock<T>(outbox: &Mutex<Outbox<T>>) -> MutexGuard<'_, Outbox<T>> {
    outbox.lock().unwrap_or_else(PoisonError::into_inner)
}

fn deliver<T>(outbox: &Mutex<Outbox<T>>, message: T, failure: &str) -> Result<(), UseCaseError> {
    let mut outbox = lock(outbox);
    if outbox.refusing {
        return Err(UseCaseError::ExternalService(failure.to_string()));
    }
    outbox.sent.push(message);
    Ok(())
}

#[derive(Default)]
pub struct InMemoryEmailGateway {
    outbox: Mutex<Outbox<EmailMessage>>,
}

impl InMemoryEmailGateway {
    pub fn sent(&self) -> Vec<EmailMessage> {
        lock(&self.outbox).sent.clone()
    }

    pub fn refuse(&self, refusing: bool) {
        lock(&self.outbox).refusing = refusing;
    }
}

#[async_trait]
impl EmailGateway for InMemoryEmailGateway {
    async fn send(&self, message: &EmailMessage) -> Result<(), UseCaseError> {
        deliver(&self.outbox, message.clone(), "email_refused")
    }
}

#[derive(Default)]
pub struct InMemoryWhatsAppGateway {
    outbox: Mutex<Outbox<(String, String)>>,
}

impl InMemoryWhatsAppGateway {
    pub fn sent(&self) -> Vec<(String, String)> {
        lock(&self.outbox).sent.clone()
    }

    pub fn refuse(&self, refusing: bool) {
        lock(&self.outbox).refusing = refusing;
    }
}

#[async_trait]
impl WhatsAppGateway for InMemoryWhatsAppGateway {
    async fn send_code(&self, phone: &Phone, code: &str) -> Result<(), UseCaseError> {
        let message = (phone.as_e164().to_string(), code.to_string());
        deliver(&self.outbox, message, WHATSAPP_REFUSED)
    }
}

#[derive(Default)]
pub struct InMemorySmsGateway {
    outbox: Mutex<Outbox<(String, String)>>,
}

impl InMemorySmsGateway {
    pub fn sent(&self) -> Vec<(String, String)> {
        lock(&self.outbox).sent.clone()
    }
}

#[async_trait]
impl SmsGateway for InMemorySmsGateway {
    async fn send_code(&self, phone: &Phone, code: &str) -> Result<(), UseCaseError> {
        let message = (phone.as_e164().to_string(), code.to_string());
        deliver(&self.outbox, message, "sms_refused")
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[tokio::test]
    async fn fakes_keep_what_was_accepted_and_refuse_on_demand() {
        let phone = Phone::parse("62900000000").unwrap();
        let message = EmailMessage {
            id: Uuid::now_v7(),
            takes_replies: false,
            to: "ana@example.com".into(),
            subject: "Seu código".into(),
            text: "123456".into(),
        };
        let email = InMemoryEmailGateway::default();
        let whatsapp = InMemoryWhatsAppGateway::default();
        let sms = InMemorySmsGateway::default();
        let code = ("+5562900000000".to_string(), "123456".to_string());

        email.send(&message).await.unwrap();
        whatsapp.send_code(&phone, "123456").await.unwrap();
        sms.send_code(&phone, "123456").await.unwrap();
        email.refuse(true);
        whatsapp.refuse(true);
        let refused_email = email.send(&message).await.unwrap_err();
        let refused_code = whatsapp.send_code(&phone, "654321").await.unwrap_err();

        assert!(email.sent() == vec![message]);
        assert_eq!(whatsapp.sent(), vec![code.clone()]);
        assert_eq!(sms.sent(), vec![code]);
        assert_eq!(refused_email.status().as_u16(), 502);
        assert_eq!(refused_code.status().as_u16(), 502);
    }
}

/// Accepts any address that starts with `https://`, and answers `Sent` when it has no other answer left.
#[derive(Default)]
pub struct InMemoryPushGateway {
    sent: Mutex<Vec<(String, String)>>,
    answers: Mutex<VecDeque<PushOutcome>>,
}

impl InMemoryPushGateway {
    pub fn sent(&self) -> Vec<(String, String)> {
        let sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        sent.clone()
    }

    pub fn answer(&self, outcome: PushOutcome) {
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.push_back(outcome);
    }
}

#[async_trait]
impl PushGateway for InMemoryPushGateway {
    fn public_key(&self) -> &str {
        "invented-public-key"
    }

    fn accepts(&self, subscription: &PushSubscription) -> bool {
        subscription.endpoint.starts_with("https://")
    }

    async fn send(
        &self,
        subscription: &PushSubscription,
        text: &str,
        _time_to_live: Duration,
    ) -> PushOutcome {
        let message = (subscription.endpoint.clone(), text.to_string());
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        sent.push(message);
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.pop_front().unwrap_or(PushOutcome::Sent)
    }
}
