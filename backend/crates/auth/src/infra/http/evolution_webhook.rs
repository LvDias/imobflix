use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::http::header::{AUTHORIZATION, HeaderMap};
use axum::routing::post;
use axum::{Json, Router};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::Deserialize;
use shared_kernel::UseCaseError;

use crate::context::AuthContext;
use crate::infra::gateways::message_reference;

#[derive(Deserialize)]
struct Claims {
    app: String,
    action: String,
}

#[derive(Deserialize)]
struct Event {
    event: String,
    data: EventData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventData {
    #[serde(default)]
    key_id: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    state: String,
}

pub fn router(context: &AuthContext) -> Router {
    match &context.config.evolution_webhook_key {
        Some(key) => Router::new()
            .route("/webhooks/evolution", post(receive))
            .with_state(key.clone()),
        None => Router::new(),
    }
}

async fn receive(
    State(key): State<String>,
    headers: HeaderMap,
    event: Result<Json<Event>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    if !is_from_evolution(&key, &headers) {
        return Err(UseCaseError::Unauthorized);
    }
    let Json(event) = event?;
    match event.event.as_str() {
        "messages.update" => log_status(&event.data),
        "connection.update" if event.data.state == "close" => {
            tracing::error!("the WhatsApp number is disconnected from Evolution");
        }
        _ => {}
    }
    Ok(StatusCode::NO_CONTENT)
}

fn is_from_evolution(key: &str, headers: &HeaderMap) -> bool {
    let token = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "));
    let (Some(token), Ok(key)) = (token, DecodingKey::from_secret(key.as_bytes())) else {
        return false;
    };
    decode::<Claims>(token, &key, &Validation::new(Algorithm::HS256))
        .is_ok_and(|token| token.claims.app == "evolution" && token.claims.action == "webhook")
}

fn log_status(data: &EventData) {
    let message = message_reference(&data.key_id);
    match data.status.as_str() {
        "SENT" | "PENDING" | "SERVER_ACK" => {
            tracing::info!(message, status = "accepted", "WhatsApp status");
        }
        "DELIVERED" | "DELIVERY_ACK" => {
            tracing::info!(message, status = "delivered", "WhatsApp status");
        }
        "READ" | "PLAYED" => tracing::info!(message, status = "read", "WhatsApp status"),
        "FAILED" | "ERROR" => tracing::warn!(message, status = "failed", "WhatsApp status"),
        _ => tracing::warn!(message, status = "unknown", "WhatsApp status"),
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde_json::{Value, json};
    use shared_kernel::clock;
    use tower::ServiceExt;

    use super::*;
    use crate::infra::gateways::stub::captured_logs;
    use crate::test_support::unreachable_context;

    const KEY: &str = "0123456789abcdef0123456789abcdef";
    const WAMID: &str = "wamid.HBgNNTU2MjkwMDAwMDAwMBUCABEYEg==";

    fn claims(expires_in: i64) -> Value {
        let now = clock::now().unix_timestamp();
        json!({ "iat": now, "exp": now + expires_in, "app": "evolution", "action": "webhook" })
    }

    fn token(algorithm: Algorithm, claims: &Value, key: &str) -> String {
        let key = EncodingKey::from_secret(key.as_bytes()).unwrap();
        encode(&Header::new(algorithm), claims, &key).unwrap()
    }

    fn valid_token() -> String {
        token(Algorithm::HS256, &claims(600), KEY)
    }

    fn status_event(status: &str) -> String {
        json!({
            "event": "messages.update",
            "instance": "otp",
            "data": {
                "messageId": "internal",
                "keyId": WAMID,
                "remoteJid": "5562900000000@s.whatsapp.net",
                "fromMe": false,
                "status": status,
            },
            "apikey": null,
        })
        .to_string()
    }

    async fn post_event(key: Option<&str>, token: Option<&str>, body: String) -> StatusCode {
        let mut context = unreachable_context();
        context.config.evolution_webhook_key = key.map(str::to_string);
        let mut request =
            Request::post("/webhooks/evolution").header("content-type", "application/json");
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        crate::infra::http::router(context)
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap()
            .status()
    }

    #[tokio::test]
    async fn only_a_valid_evolution_token_is_accepted() {
        let without = |claim: &str| {
            let mut claims = claims(600);
            claims.as_object_mut().unwrap().remove(claim);
            token(Algorithm::HS256, &claims, KEY)
        };
        let with = |claim: &str, value: &str| {
            let mut claims = claims(600);
            claims[claim] = json!(value);
            token(Algorithm::HS256, &claims, KEY)
        };
        let valid = valid_token();
        let (_, signed) = valid.split_once('.').unwrap();
        let (payload, _) = signed.split_once('.').unwrap();
        let unsigned = format!("eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.{payload}.");
        let refused = [
            token(Algorithm::HS256, &claims(600), &"f".repeat(32)),
            token(Algorithm::HS512, &claims(600), KEY),
            token(Algorithm::HS256, &claims(-120), KEY),
            without("exp"),
            without("app"),
            without("action"),
            with("app", "other"),
            with("action", "other"),
            unsigned,
            String::new(),
        ];

        let event = || status_event("DELIVERED");
        assert_eq!(post_event(Some(KEY), Some(&valid), event()).await, 204);
        assert_eq!(post_event(Some(KEY), None, event()).await, 401);
        assert_eq!(post_event(Some(KEY), None, "{".into()).await, 401);
        for token in refused {
            let status = post_event(Some(KEY), Some(&token), event()).await;
            assert_eq!(status, 401, "{token}");
        }
    }

    #[tokio::test]
    async fn it_passes_the_csrf_protection_with_only_its_own_token() {
        let mut context = unreachable_context();
        context.config.evolution_webhook_key = Some(KEY.to_string());
        let api = crate::infra::http::router(context.clone());
        let router = Router::new().nest("/api", crate::infra::http::protect(api, &context));

        for (token, status) in [(valid_token(), 204), ("forged".to_string(), 401)] {
            let request = Request::post("/api/webhooks/evolution")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(status_event("DELIVERED")))
                .unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), status);
        }
    }

    #[tokio::test]
    async fn the_route_does_not_exist_without_a_key() {
        let status = post_event(None, Some(&valid_token()), status_event("READ")).await;
        assert_eq!(status, 404);
    }

    #[tokio::test]
    async fn statuses_of_both_modes_are_only_logged_without_the_phone() {
        for (status, expected) in [
            ("SENT", "accepted"),
            ("SERVER_ACK", "accepted"),
            ("DELIVERED", "delivered"),
            ("DELIVERY_ACK", "delivered"),
            ("READ", "read"),
            ("PLAYED", "read"),
            ("FAILED", "failed"),
            ("ERROR", "failed"),
            ("5562900000000", "unknown"),
        ] {
            let token = valid_token();
            let (code, logs) =
                captured_logs(post_event(Some(KEY), Some(&token), status_event(status))).await;

            assert_eq!(code, 204);
            assert!(logs.contains(&message_reference(WAMID)), "{logs}");
            assert!(
                logs.contains(&format!("status=\"{expected}\"")),
                "{status}: {logs}"
            );
            assert!(!logs.contains("62900000000"), "{logs}");
            assert!(!logs.contains(WAMID), "{logs}");
        }
    }

    #[tokio::test]
    async fn a_closed_connection_is_logged_as_an_error_and_other_events_are_ignored() {
        let token = valid_token();
        let closed = json!({ "event": "connection.update", "data": { "state": "close" } });
        let opened = json!({ "event": "connection.update", "data": { "state": "open" } });

        let (code, logs) =
            captured_logs(post_event(Some(KEY), Some(&token), closed.to_string())).await;
        assert_eq!(code, 204);
        assert!(logs.contains("ERROR"), "{logs}");

        let (code, logs) =
            captured_logs(post_event(Some(KEY), Some(&token), opened.to_string())).await;
        assert_eq!(code, 204);
        assert!(!logs.contains("ERROR"), "{logs}");
        assert_eq!(post_event(Some(KEY), Some(&token), "{".into()).await, 422);
    }
}
