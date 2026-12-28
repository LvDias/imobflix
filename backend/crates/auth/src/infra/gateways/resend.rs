use std::time::Duration;

use async_trait::async_trait;
use reqwest::header::{AUTHORIZATION, HeaderValue, RETRY_AFTER};
use reqwest::{Client, Response};
use serde_json::{Value, json};
use shared_kernel::UseCaseError;

use super::{http_client, secret_header};
use crate::application::gateways::{EMAIL_QUOTA_OVER, EmailGateway, EmailMessage};

const ENDPOINT: &str = "https://api.resend.com/emails";
const TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_DELAY: Duration = Duration::from_secs(1);
const MAX_RETRY_AFTER: Duration = Duration::from_secs(5);
const ATTEMPTS: u32 = 3;

pub struct ResendEmailGateway {
    client: Client,
    endpoint: String,
    authorization: HeaderValue,
    from: String,
    support: Option<String>,
    retry_delay: Duration,
}

enum Outcome {
    Sent,
    Retry(Duration),
    QuotaOver,
    Refused,
}

impl ResendEmailGateway {
    pub fn new(api_key: &str, from: &str, support: Option<String>) -> Result<Self, String> {
        Ok(Self {
            client: http_client(TIMEOUT)?,
            endpoint: ENDPOINT.to_string(),
            authorization: secret_header(&format!("Bearer {api_key}"))?,
            from: from.to_string(),
            support,
            retry_delay: RETRY_DELAY,
        })
    }

    fn body(&self, message: &EmailMessage) -> Value {
        let mut body = json!({
            "from": self.from,
            "to": [message.to],
            "subject": message.subject,
            "text": message.text,
        });
        if let Some(support) = self.support.as_ref().filter(|_| message.takes_replies) {
            body["reply_to"] = json!(support);
        }
        body
    }

    async fn attempt(&self, message: &EmailMessage) -> Outcome {
        let response = self
            .client
            .post(&self.endpoint)
            .header(AUTHORIZATION, self.authorization.clone())
            .header("Idempotency-Key", format!("email/{}", message.id))
            .json(&self.body(message))
            .send()
            .await;
        match response {
            Ok(response) => self.read(response).await,
            Err(error) => {
                tracing::warn!(timeout = error.is_timeout(), "Resend did not answer");
                Outcome::Retry(self.retry_delay)
            }
        }
    }

    async fn read(&self, response: Response) -> Outcome {
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok()?.parse().ok())
            .map_or(self.retry_delay, Duration::from_secs);
        let body: Value = response.json().await.unwrap_or_default();
        if status == 200 {
            tracing::info!(id = ?body["id"].as_str(), "Resend accepted the e-mail");
            return Outcome::Sent;
        }
        let name = body["name"].as_str().unwrap_or_default();
        // The key is the id of the e-mail, so a first text most likely went. Resend does not say whether a request that
        // failed keeps its key: if it does, this counts as sent an e-mail that never left.
        if (status, name) == (409, "invalid_idempotent_request") {
            tracing::warn!(
                "Resend already knows the key of this e-mail with another text, counted as sent"
            );
            return Outcome::Sent;
        }
        let retry = match (status, name) {
            (409, "concurrent_idempotent_requests") | (500.., _) => Some(self.retry_delay),
            (429, "rate_limit_exceeded") if retry_after <= MAX_RETRY_AFTER => Some(retry_after),
            _ => None,
        };
        match retry {
            Some(wait) => {
                tracing::warn!(status, ?name, "Resend failed for now");
                Outcome::Retry(wait)
            }
            None => {
                tracing::error!(status, ?name, "Resend refused the e-mail");
                match name {
                    "daily_quota_exceeded" | "monthly_quota_exceeded" => Outcome::QuotaOver,
                    _ => Outcome::Refused,
                }
            }
        }
    }
}

#[async_trait]
impl EmailGateway for ResendEmailGateway {
    async fn send(&self, message: &EmailMessage) -> Result<(), UseCaseError> {
        for attempt in 1..=ATTEMPTS {
            match self.attempt(message).await {
                Outcome::Sent => return Ok(()),
                Outcome::Retry(wait) if attempt < ATTEMPTS => tokio::time::sleep(wait).await,
                Outcome::QuotaOver => {
                    return Err(UseCaseError::ExternalService(EMAIL_QUOTA_OVER.into()));
                }
                Outcome::Retry(_) | Outcome::Refused => break,
            }
        }
        Err(UseCaseError::ExternalService("email_refused".into()))
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::infra::gateways::stub::{Reply, Stub, captured_logs};

    fn gateway(stub: &Stub) -> ResendEmailGateway {
        ResendEmailGateway {
            client: http_client(Duration::from_millis(300)).unwrap(),
            endpoint: format!("{}/emails", stub.url),
            retry_delay: Duration::ZERO,
            ..ResendEmailGateway::new(
                "re_invented",
                "Imobflix <no-reply@mail.example.com>",
                Some("suporte@example.com".into()),
            )
            .unwrap()
        }
    }

    fn message() -> EmailMessage {
        EmailMessage {
            id: Uuid::now_v7(),
            takes_replies: false,
            to: "ana@example.com".into(),
            subject: "Seu código de verificação".into(),
            text: "Seu código é 12345678.".into(),
        }
    }

    fn accepted() -> Reply {
        (200, json!({ "id": "49a3999c-0ce1-4ea6-ab68-afcd6dc2e794" })).into()
    }

    fn failure(status: u16, name: &str) -> Reply {
        (
            status,
            json!({ "statusCode": status, "name": name, "message": "to ana@example.com" }),
        )
            .into()
    }

    #[tokio::test]
    async fn sends_the_documented_request() {
        let stub = Stub::start([accepted()]).await;
        let message = message();

        gateway(&stub).send(&message).await.unwrap();

        let [request] = stub.requests().try_into().ok().unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/emails");
        assert_eq!(request.headers["authorization"], "Bearer re_invented");
        assert_eq!(request.headers["user-agent"], "backend/1.0");
        assert_eq!(request.headers["content-type"], "application/json");
        assert_eq!(
            request.headers["idempotency-key"],
            format!("email/{}", message.id).as_str()
        );
        assert_eq!(
            request.body,
            json!({
                "from": "Imobflix <no-reply@mail.example.com>",
                "to": ["ana@example.com"],
                "subject": "Seu código de verificação",
                "text": "Seu código é 12345678.",
            })
        );
    }

    #[tokio::test]
    async fn an_answer_reaches_the_support_only_when_the_email_takes_it() {
        let stub = Stub::start([accepted(), accepted(), accepted()]).await;
        let with_support = gateway(&stub);
        let without = ResendEmailGateway {
            support: None,
            ..gateway(&stub)
        };
        let notice = EmailMessage {
            takes_replies: true,
            ..message()
        };

        with_support.send(&notice).await.unwrap();
        with_support.send(&message()).await.unwrap();
        without.send(&notice).await.unwrap();

        let sent = stub.requests();
        let reply_to: Vec<_> = sent.iter().map(|one| one.body.get("reply_to")).collect();
        assert_eq!(reply_to, [Some(&json!("suporte@example.com")), None, None]);
    }

    #[test]
    fn the_real_endpoint_is_resend() {
        let gateway = ResendEmailGateway::new("re_invented", "no-reply@example.com", None).unwrap();
        assert_eq!(gateway.endpoint, "https://api.resend.com/emails");
        assert!(ResendEmailGateway::new("re_\n", "no-reply@example.com", None).is_err());
    }

    #[tokio::test]
    async fn temporary_failures_repeat_the_same_key_and_body() {
        let limited = Reply {
            retry_after: Some("0"),
            ..failure(429, "rate_limit_exceeded")
        };
        let slow = Reply {
            delay: Duration::from_secs(2),
            ..accepted()
        };
        for temporary in [
            limited,
            slow,
            failure(409, "concurrent_idempotent_requests"),
            failure(500, "application_error"),
            failure(503, "service_unavailable"),
        ] {
            let stub = Stub::start([temporary, accepted()]).await;

            gateway(&stub).send(&message()).await.unwrap();

            let [first, second] = stub.requests().try_into().ok().unwrap();
            assert_eq!(first.raw, second.raw);
            assert_eq!(
                first.headers["idempotency-key"],
                second.headers["idempotency-key"]
            );
        }
    }

    #[tokio::test]
    async fn an_email_whose_key_is_known_with_another_text_counts_as_sent() {
        let stub = Stub::start([failure(409, "invalid_idempotent_request"), accepted()]).await;

        let (result, logs) = captured_logs(gateway(&stub).send(&message())).await;

        result.unwrap();
        assert_eq!(stub.requests().len(), 1);
        assert!(
            logs.contains("already knows the key of this e-mail"),
            "{logs}"
        );
        assert!(!logs.contains("ana@"), "{logs}");
    }

    #[tokio::test]
    async fn gives_up_after_three_attempts() {
        let stub = Stub::start((0..5).map(|_| failure(503, "service_unavailable"))).await;

        let error = gateway(&stub).send(&message()).await.unwrap_err();

        assert_eq!(error.status().as_u16(), 502);
        assert_eq!(stub.requests().len(), 3);
    }

    #[tokio::test]
    async fn an_unreachable_resend_is_an_external_failure() {
        let gateway = ResendEmailGateway {
            endpoint: "http://127.0.0.1:1/emails".into(),
            retry_delay: Duration::ZERO,
            ..ResendEmailGateway::new("re_invented", "no-reply@example.com", None).unwrap()
        };

        let (result, logs) = captured_logs(gateway.send(&message())).await;

        assert_eq!(result.unwrap_err().status().as_u16(), 502);
        assert_eq!(logs.matches("Resend did not answer").count(), 3, "{logs}");
        for secret in ["ana@", "12345678", "re_invented"] {
            assert!(!logs.contains(secret), "{secret} in {logs}");
        }
    }

    #[tokio::test]
    async fn permanent_failures_are_not_repeated() {
        let long_wait = Reply {
            retry_after: Some("60"),
            ..failure(429, "rate_limit_exceeded")
        };
        for permanent in [
            long_wait,
            failure(400, "validation_error"),
            failure(401, "restricted_api_key"),
            failure(403, "validation_error"),
            failure(403, "suspended_api_key"),
            failure(404, "not_found"),
            failure(405, "method_not_allowed"),
            failure(409, "a_conflict_of_another_kind"),
            failure(422, "invalid_parameter"),
            failure(429, "daily_quota_exceeded"),
            failure(429, "monthly_quota_exceeded"),
        ] {
            let stub = Stub::start([permanent, accepted()]).await;

            assert!(gateway(&stub).send(&message()).await.is_err());
            assert_eq!(stub.requests().len(), 1);
        }
    }

    #[tokio::test]
    async fn a_quota_that_is_over_is_told_apart_from_a_refusal() {
        for (name, told) in [
            ("daily_quota_exceeded", EMAIL_QUOTA_OVER),
            ("monthly_quota_exceeded", EMAIL_QUOTA_OVER),
            ("rate_limit_exceeded", "email_refused"),
        ] {
            let stub = Stub::start((0..3).map(|_| failure(429, name))).await;

            let error = gateway(&stub).send(&message()).await.unwrap_err();

            assert!(
                matches!(&error, UseCaseError::ExternalService(code) if code == told),
                "{name}: {error}"
            );
        }
    }

    #[tokio::test]
    async fn logs_carry_no_address_code_or_key() {
        let stub = Stub::start([
            failure(503, "service_unavailable"),
            failure(403, "validation_error"),
            accepted(),
        ])
        .await;
        let gateway = gateway(&stub);
        let (_, logs) = captured_logs(async {
            assert!(gateway.send(&message()).await.is_err());
            assert!(gateway.send(&message()).await.is_ok());
        })
        .await;

        assert!(logs.contains("Resend refused the e-mail"), "{logs}");
        assert!(logs.contains("Resend accepted the e-mail"), "{logs}");
        for secret in ["ana@", "12345678", "re_invented"] {
            assert!(!logs.contains(secret), "{secret} in {logs}");
        }
    }
}
