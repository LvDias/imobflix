use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, Url};
use serde_json::json;
use shared_kernel::UseCaseError;

use super::{code_text, http_client};
use crate::application::gateways::{EmailGateway, EmailMessage, WhatsAppGateway};
use crate::enterprise::value_objects::Phone;

const TIMEOUT: Duration = Duration::from_secs(5);
const SENDER: &str = "no-reply@imobflix.localhost";

pub struct MailpitGateway {
    client: Client,
    url: Url,
}

impl MailpitGateway {
    pub fn new(base_url: &str) -> Result<Self, String> {
        Ok(Self {
            client: http_client(TIMEOUT)?,
            url: Url::parse(base_url)
                .and_then(|url| url.join("/api/v1/send"))
                .map_err(|_| "the Mailpit address must be a URL".to_string())?,
        })
    }

    async fn deliver(&self, to: &str, subject: &str, text: &str) -> Result<(), UseCaseError> {
        self.client
            .post(self.url.clone())
            .json(&json!({
                "From": { "Name": "Imobflix", "Email": SENDER },
                "To": [{ "Email": to }],
                "Subject": subject,
                "Text": text,
            }))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map(|_| ())
            .map_err(|_| UseCaseError::ExternalService("mailpit_refused".into()))
    }
}

#[async_trait]
impl EmailGateway for MailpitGateway {
    async fn send(&self, message: &EmailMessage) -> Result<(), UseCaseError> {
        self.deliver(&message.to, &message.subject, &message.text)
            .await
    }
}

#[async_trait]
impl WhatsAppGateway for MailpitGateway {
    async fn send_code(&self, phone: &Phone, code: &str) -> Result<(), UseCaseError> {
        let phone = phone.as_e164();
        let to = format!("{}@whatsapp.localhost", phone.trim_start_matches('+'));
        self.deliver(&to, &format!("WhatsApp para {phone}"), &code_text(code))
            .await
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::infra::gateways::stub::Stub;

    #[tokio::test]
    async fn emails_and_whatsapp_codes_land_in_mailpit() {
        let stub = Stub::start([(200, json!({ "ID": "1" })), (200, json!({ "ID": "2" }))]).await;
        let gateway = MailpitGateway::new(&stub.url).unwrap();
        let message = EmailMessage {
            id: Uuid::now_v7(),
            takes_replies: false,
            to: "ana@example.com".into(),
            subject: "Seu código".into(),
            text: "123456".into(),
        };

        gateway.send(&message).await.unwrap();
        gateway
            .send_code(&Phone::parse("62900000000").unwrap(), "654321")
            .await
            .unwrap();

        let requests = stub.requests();
        assert_eq!(requests[0].path, "/api/v1/send");
        assert_eq!(
            requests[0].body,
            json!({
                "From": { "Name": "Imobflix", "Email": "no-reply@imobflix.localhost" },
                "To": [{ "Email": "ana@example.com" }],
                "Subject": "Seu código",
                "Text": "123456",
            })
        );
        assert_eq!(
            requests[1].body["To"][0]["Email"],
            "5562900000000@whatsapp.localhost"
        );
        assert_eq!(requests[1].body["Subject"], "WhatsApp para +5562900000000");
        assert!(
            requests[1].body["Text"]
                .as_str()
                .unwrap()
                .contains("654321")
        );
    }

    #[tokio::test]
    async fn a_refusal_is_an_external_failure() {
        let stub = Stub::start([(400, json!({ "Error": "invalid" }))]).await;
        let gateway = MailpitGateway::new(&stub.url).unwrap();

        let error = gateway
            .send_code(&Phone::parse("62900000000").unwrap(), "654321")
            .await
            .unwrap_err();

        assert_eq!(error.status().as_u16(), 502);
        assert!(MailpitGateway::new("mailpit").is_err());
    }
}
