use std::time::Duration;

use async_trait::async_trait;
use aws_lc_rs::digest::{SHA256, digest};
use reqwest::header::HeaderValue;
use reqwest::{Client, Url};
use serde_json::{Value, json};
use shared_kernel::UseCaseError;

use super::{code_text, http_client, secret_header};
use crate::application::gateways::{
    WHATSAPP_NUMBER_UNREACHABLE, WHATSAPP_OUTCOME_UNKNOWN, WHATSAPP_REFUSED, WhatsAppGateway,
};
use crate::enterprise::value_objects::Phone;

const TIMEOUT: Duration = Duration::from_secs(10);
const RETRY_DELAY: Duration = Duration::from_secs(1);
const TEMPLATE: &str = "verification_code";
const TEMPLATE_LANGUAGE: &str = "pt_BR";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WhatsAppMode {
    CloudApi,
    Baileys,
}

pub struct EvolutionWhatsAppGateway {
    client: Client,
    url: Url,
    api_key: HeaderValue,
    mode: WhatsAppMode,
    retry_delay: Duration,
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Sent(String),
    Temporary,
    Limited,
    NumberUnreachable,
    Refused,
    Unknown,
}

impl EvolutionWhatsAppGateway {
    pub fn new(
        base_url: &str,
        instance: &str,
        api_key: &str,
        mode: WhatsAppMode,
    ) -> Result<Self, String> {
        let route = match mode {
            WhatsAppMode::CloudApi => "sendTemplate",
            WhatsAppMode::Baileys => "sendText",
        };
        let invalid = || "the Evolution address must be an http or https URL".to_string();
        let mut url = Url::parse(base_url).map_err(|_| invalid())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(invalid());
        }
        url.path_segments_mut()
            .map_err(|()| invalid())?
            .pop_if_empty()
            .extend(["message", route, instance]);
        Ok(Self {
            client: http_client(TIMEOUT)?,
            url,
            api_key: secret_header(api_key)?,
            mode,
            retry_delay: RETRY_DELAY,
        })
    }

    fn body(&self, phone: &Phone, code: &str) -> Value {
        let number = phone.as_e164().trim_start_matches('+');
        match self.mode {
            WhatsAppMode::CloudApi => {
                let parameters = json!([{ "type": "text", "text": code }]);
                json!({
                    "number": number,
                    "name": TEMPLATE,
                    "language": TEMPLATE_LANGUAGE,
                    "components": [
                        { "type": "body", "parameters": parameters },
                        { "type": "button", "sub_type": "url", "index": "0", "parameters": parameters },
                    ],
                })
            }
            WhatsAppMode::Baileys => json!({
                "number": number,
                "text": code_text(code),
                "linkPreview": false,
            }),
        }
    }

    async fn attempt(&self, body: &Value) -> Outcome {
        let response = self
            .client
            .post(self.url.clone())
            .header("apikey", self.api_key.clone())
            .json(body)
            .send()
            .await;
        let response = match response {
            Ok(response) => response,
            Err(error) => {
                let not_sent = error.is_connect();
                tracing::error!(not_sent, "Evolution did not answer");
                return if not_sent {
                    Outcome::Refused
                } else {
                    Outcome::Unknown
                };
            }
        };
        let status = response.status().as_u16();
        let answer = response.json().await.unwrap_or_default();
        let outcome = classify(status, &answer);
        let meta_code = answer["code"].as_i64();
        match &outcome {
            Outcome::Sent(id) => {
                tracing::info!(
                    message = message_reference(id),
                    "Evolution accepted the message"
                );
            }
            Outcome::Temporary | Outcome::Limited | Outcome::NumberUnreachable => {
                tracing::warn!(status, meta_code, ?outcome, "WhatsApp message not sent");
            }
            Outcome::Refused | Outcome::Unknown => {
                tracing::error!(status, meta_code, ?outcome, "WhatsApp message not sent");
            }
        }
        outcome
    }
}

fn classify(status: u16, answer: &Value) -> Outcome {
    match status {
        201 => match (answer["key"]["id"].as_str(), answer["code"].as_i64()) {
            (Some(id), _) if !id.is_empty() => Outcome::Sent(id.to_string()),
            (_, Some(131_000 | 131_016)) => Outcome::Temporary,
            (_, Some(4 | 80_007 | 130_429 | 131_056)) => Outcome::Limited,
            (_, Some(131_026)) => Outcome::NumberUnreachable,
            (_, Some(_)) => Outcome::Refused,
            (_, None) => Outcome::Unknown,
        },
        400 if says_number_does_not_exist(&answer["response"]["message"]) => {
            Outcome::NumberUnreachable
        }
        401 | 403 | 404 | 500 => Outcome::Refused,
        _ => Outcome::Unknown,
    }
}

fn says_number_does_not_exist(message: &Value) -> bool {
    match message {
        Value::Array(items) => items.iter().any(says_number_does_not_exist),
        other => other["exists"] == false,
    }
}

pub fn message_reference(id: &str) -> String {
    let hash = digest(&SHA256, id.as_bytes());
    let start = hash.as_ref().iter().take(8);
    start.map(|byte| format!("{byte:02x}")).collect()
}

#[async_trait]
impl WhatsAppGateway for EvolutionWhatsAppGateway {
    async fn send_code(&self, phone: &Phone, code: &str) -> Result<(), UseCaseError> {
        let body = self.body(phone, code);
        let mut outcome = self.attempt(&body).await;
        if outcome == Outcome::Temporary {
            tokio::time::sleep(self.retry_delay).await;
            outcome = self.attempt(&body).await;
        }
        let failure = match outcome {
            Outcome::Sent(_) => return Ok(()),
            Outcome::Temporary | Outcome::Limited | Outcome::Refused => WHATSAPP_REFUSED,
            Outcome::NumberUnreachable => WHATSAPP_NUMBER_UNREACHABLE,
            Outcome::Unknown => WHATSAPP_OUTCOME_UNKNOWN,
        };
        Err(UseCaseError::ExternalService(failure.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::gateways::stub::{Reply, Stub, captured_logs};

    const WAMID: &str = "wamid.HBgNNTU2MjkwMDAwMDAwMBUCABEYEg==";

    fn gateway(stub: &Stub, mode: WhatsAppMode) -> EvolutionWhatsAppGateway {
        EvolutionWhatsAppGateway {
            client: http_client(Duration::from_millis(300)).unwrap(),
            retry_delay: Duration::ZERO,
            ..EvolutionWhatsAppGateway::new(&stub.url, "otp", "instance-key", mode).unwrap()
        }
    }

    fn phone() -> Phone {
        Phone::parse("62900000000").unwrap()
    }

    fn accepted() -> (u16, Value) {
        (
            201,
            json!({
                "key": { "fromMe": true, "id": WAMID, "remoteJid": "5562900000000@s.whatsapp.net" },
                "message": { "conversation": "Seu código é 123456" },
                "status": "PENDING",
            }),
        )
    }

    fn meta_refusal(code: i64) -> (u16, Value) {
        (
            201,
            json!({ "message": "(#1) to 5562900000000", "type": "OAuthException", "code": code }),
        )
    }

    fn evolution_error(status: u16, message: Value) -> (u16, Value) {
        (
            status,
            json!({ "status": status, "error": "Error", "response": { "message": message } }),
        )
    }

    async fn send(mode: WhatsAppMode, reply: impl Into<Reply>) -> (Result<(), String>, usize) {
        let stub = Stub::start([reply.into(), accepted().into()]).await;
        let result = gateway(&stub, mode).send_code(&phone(), "123456").await;
        let result = result.map_err(|error| match error {
            UseCaseError::ExternalService(code) => code,
            other => panic!("{other:?}"),
        });
        (result, stub.requests().len())
    }

    #[tokio::test]
    async fn cloud_api_sends_the_approved_template() {
        let stub = Stub::start([accepted()]).await;

        gateway(&stub, WhatsAppMode::CloudApi)
            .send_code(&phone(), "123456")
            .await
            .unwrap();

        let [request] = stub.requests().try_into().ok().unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/message/sendTemplate/otp");
        assert_eq!(request.headers["apikey"], "instance-key");
        assert_eq!(request.headers["content-type"], "application/json");
        assert_eq!(
            request.body,
            json!({
                "number": "5562900000000",
                "name": "verification_code",
                "language": "pt_BR",
                "components": [
                    { "type": "body", "parameters": [{ "type": "text", "text": "123456" }] },
                    { "type": "button", "sub_type": "url", "index": "0",
                      "parameters": [{ "type": "text", "text": "123456" }] },
                ],
            })
        );
    }

    #[tokio::test]
    async fn baileys_sends_plain_text() {
        let stub = Stub::start([accepted()]).await;

        gateway(&stub, WhatsAppMode::Baileys)
            .send_code(&phone(), "123456")
            .await
            .unwrap();

        let [request] = stub.requests().try_into().ok().unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/message/sendText/otp");
        assert_eq!(request.headers["apikey"], "instance-key");
        assert_eq!(
            request.body,
            json!({
                "number": "5562900000000",
                "text": "Seu código do Imobflix é 123456. Ele vale por 10 minutos. Não passe para ninguém. Se não foi você que pediu, ignore.",
                "linkPreview": false,
            })
        );
    }

    #[tokio::test]
    async fn status_201_without_a_message_id_is_not_sent() {
        for code in [190, 131_042, 131_048, 132_000, 132_001, 132_015, 132_016] {
            let result = send(WhatsAppMode::CloudApi, meta_refusal(code)).await;
            assert_eq!(result, (Err("whatsapp_refused".into()), 1), "{code}");
        }
        for code in [4, 80_007, 130_429, 131_056] {
            let result = send(WhatsAppMode::CloudApi, meta_refusal(code)).await;
            assert_eq!(result, (Err("whatsapp_refused".into()), 1), "{code}");
        }
        let result = send(WhatsAppMode::CloudApi, meta_refusal(131_026)).await;
        assert_eq!(result, (Err("whatsapp_number_unreachable".into()), 1));
        for answer in [json!({}), json!({ "key": { "id": "" } }), json!("ok")] {
            let result = send(WhatsAppMode::CloudApi, (201, answer)).await;
            assert_eq!(result, (Err("whatsapp_outcome_unknown".into()), 1));
        }
    }

    #[tokio::test]
    async fn only_a_temporary_meta_refusal_is_repeated_and_only_once() {
        for code in [131_000, 131_016] {
            let result = send(WhatsAppMode::CloudApi, meta_refusal(code)).await;
            assert_eq!(result, (Ok(()), 2), "{code}");
        }
        let stub = Stub::start((0..3).map(|_| meta_refusal(131_000))).await;
        let result = gateway(&stub, WhatsAppMode::CloudApi)
            .send_code(&phone(), "123456")
            .await;
        assert!(result.is_err());
        assert_eq!(stub.requests().len(), 2);
    }

    #[tokio::test]
    async fn evolution_errors_are_classified_in_both_modes() {
        let absent = json!({ "exists": false, "jid": "5562900000000@s.whatsapp.net" });
        for mode in [WhatsAppMode::CloudApi, WhatsAppMode::Baileys] {
            for (reply, expected) in [
                (
                    evolution_error(400, json!([absent])),
                    WHATSAPP_NUMBER_UNREACHABLE,
                ),
                (
                    evolution_error(400, json!([[absent]])),
                    WHATSAPP_NUMBER_UNREACHABLE,
                ),
                (
                    evolution_error(400, json!(["TypeError: Cannot read properties"])),
                    WHATSAPP_OUTCOME_UNKNOWN,
                ),
                (
                    evolution_error(400, json!("Error")),
                    WHATSAPP_OUTCOME_UNKNOWN,
                ),
                (
                    evolution_error(401, json!("Unauthorized")),
                    WHATSAPP_REFUSED,
                ),
                (evolution_error(404, json!(["absent"])), WHATSAPP_REFUSED),
                (evolution_error(500, json!("closed")), WHATSAPP_REFUSED),
                ((502, json!(null)), WHATSAPP_OUTCOME_UNKNOWN),
                ((302, json!(null)), WHATSAPP_OUTCOME_UNKNOWN),
            ] {
                assert_eq!(send(mode, reply).await, (Err(expected.into()), 1));
            }
        }
    }

    #[tokio::test]
    async fn a_timeout_has_an_unknown_outcome_and_is_not_repeated() {
        for mode in [WhatsAppMode::CloudApi, WhatsAppMode::Baileys] {
            let slow = Reply {
                delay: Duration::from_secs(2),
                ..accepted().into()
            };
            assert_eq!(
                send(mode, slow).await,
                (Err("whatsapp_outcome_unknown".into()), 1)
            );
        }
    }

    #[tokio::test]
    async fn an_unreachable_evolution_means_not_sent() {
        let gateway = EvolutionWhatsAppGateway::new(
            "http://127.0.0.1:1",
            "otp",
            "instance-key",
            WhatsAppMode::Baileys,
        )
        .unwrap();
        let error = gateway.send_code(&phone(), "123456").await.unwrap_err();
        assert!(matches!(error, UseCaseError::ExternalService(code) if code == WHATSAPP_REFUSED));
    }

    #[test]
    fn the_address_is_validated_and_the_instance_is_escaped() {
        let new = |url| EvolutionWhatsAppGateway::new(url, "a/b", "key", WhatsAppMode::Baileys);
        assert_eq!(
            new("https://evolution.internal/base/")
                .unwrap()
                .url
                .as_str(),
            "https://evolution.internal/base/message/sendText/a%2Fb"
        );
        for invalid in ["", "evolution", "mailto:a@example.com", "ftp://evolution"] {
            assert!(new(invalid).is_err(), "{invalid}");
        }
    }

    #[tokio::test]
    async fn logs_carry_no_phone_code_key_or_message_id() {
        let stub = Stub::start([
            accepted(),
            meta_refusal(132_001),
            meta_refusal(131_056),
            evolution_error(400, json!([{ "exists": false, "number": "5562900000000" }])),
        ])
        .await;
        let gateway = gateway(&stub, WhatsAppMode::Baileys);
        let (_, logs) = captured_logs(async {
            for _ in 0..4 {
                let _ = gateway.send_code(&phone(), "12345678").await;
            }
        })
        .await;

        assert!(logs.contains(&message_reference(WAMID)), "{logs}");
        assert!(logs.contains("132001"), "{logs}");
        for secret in ["62900000000", "12345678", "instance-key", WAMID] {
            assert!(!logs.contains(secret), "{secret} in {logs}");
        }
    }
}
