//! Web Push: the message is encrypted for the browser (RFC 8291) and signed with the key of this server (RFC 8292).

use std::time::Duration as Timeout;

use async_trait::async_trait;
use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{self, ECDH_P256, PrivateKey, UnparsedPublicKey};
use aws_lc_rs::error::Unspecified;
use aws_lc_rs::hkdf::{HKDF_SHA256, KeyType, Salt};
use aws_lc_rs::rand::{self, SystemRandom};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use reqwest::header::{AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE};
use reqwest::{Client, Url};
use serde_json::json;
use shared_kernel::{Encryption, UseCaseError, clock};
use time::{Duration, OffsetDateTime};

use super::{http_client, secret_header};
use crate::application::gateways::{PushGateway, PushOutcome, PushSubscription};

/// Changing it, or the encryption key, changes the key of every browser: each one subscribes again when the site opens.
const KEY_LABEL: &[u8] = b"imobflix web push key v1";
const TIMEOUT: Timeout = Timeout::from_secs(10);
const TOKEN_LIFETIME: Duration = Duration::hours(12);
/// Of Chrome, Edge and the others in Android, Firefox, and Safari. An address comes from the browser of the person, and
/// this server calls it: only these hosts, and what is under the ones that start with a dot.
const SERVICES: [&str; 4] = [
    "fcm.googleapis.com",
    "updates.push.services.mozilla.com",
    ".push.apple.com",
    ".notify.windows.com",
];
const MAX_ENDPOINT_LENGTH: usize = 1024;
/// A point in base64, the longer of the two keys, with its `=`.
const MAX_KEY_LENGTH: usize = 88;
const POINT_LENGTH: usize = 65;
const SECRET_LENGTH: usize = 16;
const RECORD_SIZE: u32 = 4096;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub struct WebPushGateway {
    client: Client,
    signing: EcdsaKeyPair,
    public_key: String,
    /// Whom the push service writes to when something is wrong.
    contact: String,
}

impl WebPushGateway {
    pub fn new(encryption: &Encryption, contact: String) -> Result<Self, String> {
        // About one number in four thousand million is not a key of the curve: then it is the next one.
        let (signing, public) = (0..=u8::MAX)
            .find_map(|attempt| {
                let label = [KEY_LABEL, &[attempt]].concat();
                key_pair(encryption.derive_key(&label).as_ref()).ok()
            })
            .ok_or("the key of the push notices could not be made")?;
        Ok(Self {
            client: http_client(TIMEOUT)?,
            signing,
            public_key: encode(&public),
            contact,
        })
    }

    fn authorization(&self, address: &Url, now: OffsetDateTime) -> Result<String, Unspecified> {
        let header = json!({ "typ": "JWT", "alg": "ES256" }).to_string();
        let claims = json!({
            "aud": address.origin().ascii_serialization(),
            "exp": (now + TOKEN_LIFETIME).unix_timestamp(),
            "sub": self.contact,
        })
        .to_string();
        let signed = format!(
            "{}.{}",
            encode(header.as_bytes()),
            encode(claims.as_bytes())
        );
        let signature = self.signing.sign(&SystemRandom::new(), signed.as_bytes())?;
        let (signature, key) = (encode(signature.as_ref()), &self.public_key);
        Ok(format!("vapid t={signed}.{signature}, k={key}"))
    }

    async fn post(
        &self,
        address: Url,
        subscription: &PushSubscription,
        text: &str,
        time_to_live: Duration,
    ) -> Result<PushOutcome, UseCaseError> {
        let failed = |_| UseCaseError::Internal("push message was not encrypted".into());
        let mut salt = [0; SECRET_LENGTH];
        rand::fill(&mut salt).map_err(failed)?;
        let sender = PrivateKey::generate(&ECDH_P256).map_err(failed)?;
        let body = seal(subscription, text.as_bytes(), &sender, &salt).map_err(failed)?;
        let authorization = self.authorization(&address, clock::now()).map_err(failed)?;
        let authorization = secret_header(&authorization).map_err(UseCaseError::Internal)?;
        let sent = self
            .client
            .post(address)
            .header(AUTHORIZATION, authorization)
            .header(CONTENT_ENCODING, "aes128gcm")
            .header(CONTENT_TYPE, "application/octet-stream")
            // Never zero: the service of Edge refuses it (400).
            .header("TTL", time_to_live.whole_seconds().max(1))
            .header("Urgency", "high")
            .body(body)
            .send()
            .await;
        // Never the error itself: it has the address, which is enough to send to that browser.
        Ok(match sent {
            Ok(response) => outcome(response.status().as_u16()),
            Err(error) if error.is_connect() => PushOutcome::Later,
            Err(error) => {
                tracing::warn!(
                    timeout = error.is_timeout(),
                    "a push service did not answer"
                );
                PushOutcome::Sent
            }
        })
    }
}

#[async_trait]
impl PushGateway for WebPushGateway {
    fn public_key(&self) -> &str {
        &self.public_key
    }

    fn accepts(&self, subscription: &PushSubscription) -> bool {
        let PushSubscription { p256dh, auth, .. } = subscription;
        if p256dh.len() > MAX_KEY_LENGTH || auth.len() > MAX_KEY_LENGTH {
            return false;
        }
        let is_point = decode(p256dh)
            .is_some_and(|point| point.len() == POINT_LENGTH && point.first() == Some(&4));
        let is_secret = decode(auth).is_some_and(|secret| secret.len() == SECRET_LENGTH);
        address(&subscription.endpoint).is_some() && is_point && is_secret
    }

    async fn send(
        &self,
        subscription: &PushSubscription,
        text: &str,
        time_to_live: Duration,
    ) -> PushOutcome {
        // Again: the list of the services may have changed since it was saved.
        let Some(address) = address(&subscription.endpoint) else {
            return PushOutcome::Gone;
        };
        match self.post(address, subscription, text, time_to_live).await {
            Ok(outcome) => outcome,
            Err(error) => {
                tracing::error!(%error, "a push message was not sent");
                PushOutcome::Refused
            }
        }
    }
}

fn address(endpoint: &str) -> Option<Url> {
    if endpoint.len() > MAX_ENDPOINT_LENGTH {
        return None;
    }
    let address = Url::parse(endpoint).ok()?;
    let host = address.host_str()?;
    let is_known = SERVICES
        .iter()
        .any(|service| host == *service || service.starts_with('.') && host.ends_with(service));
    let is_plain = address.scheme() == "https"
        && address.port_or_known_default() == Some(443)
        && address.username().is_empty()
        && address.password().is_none();
    (is_known && is_plain).then_some(address)
}

fn outcome(status: u16) -> PushOutcome {
    match status {
        200..=299 => PushOutcome::Sent,
        404 | 410 => PushOutcome::Gone,
        429 | 500.. => {
            tracing::warn!(status, "a push service failed for now");
            PushOutcome::Later
        }
        _ => {
            tracing::error!(status, "a push service refused a notice");
            PushOutcome::Refused
        }
    }
}

fn key_pair(private: &[u8]) -> Result<(EcdsaKeyPair, Vec<u8>), Unspecified> {
    let key = PrivateKey::from_private_key(&ECDH_P256, private).map_err(|_| Unspecified)?;
    let public = key.compute_public_key()?.as_ref().to_vec();
    let signing = EcdsaKeyPair::from_private_key_and_public_key(
        &ECDSA_P256_SHA256_FIXED_SIGNING,
        private,
        &public,
    )
    .map_err(|_| Unspecified)?;
    Ok((signing, public))
}

struct Length(usize);

impl KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

fn derive<const LENGTH: usize>(
    salt: &[u8],
    secret: &[u8],
    info: &[&[u8]],
) -> Result<[u8; LENGTH], Unspecified> {
    let mut key = [0; LENGTH];
    Salt::new(HKDF_SHA256, salt)
        .extract(secret)
        .expand(info, Length(LENGTH))?
        .fill(&mut key)?;
    Ok(key)
}

/// One record of `aes128gcm`. `sender` and `salt` are new for each message.
fn seal(
    subscription: &PushSubscription,
    message: &[u8],
    sender: &PrivateKey,
    salt: &[u8; SECRET_LENGTH],
) -> Result<Vec<u8>, Unspecified> {
    let browser = decode(&subscription.p256dh).ok_or(Unspecified)?;
    let secret = decode(&subscription.auth).ok_or(Unspecified)?;
    let public = sender.compute_public_key()?;
    let public = public.as_ref();
    let shared: [u8; 32] = agreement::agree(
        sender,
        UnparsedPublicKey::new(&ECDH_P256, browser.as_slice()),
        Unspecified,
        |agreed| derive(&secret, agreed, &[b"WebPush: info\0", &browser, public]),
    )?;
    let key: [u8; 16] = derive(salt, &shared, &[b"Content-Encoding: aes128gcm\0"])?;
    let nonce: [u8; 12] = derive(salt, &shared, &[b"Content-Encoding: nonce\0"])?;
    // The 2 says that this is the last record.
    let mut sealed = [message, &[2]].concat();
    LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &key)?).seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::empty(),
        &mut sealed,
    )?;
    let length = u8::try_from(public.len()).map_err(|_| Unspecified)?;
    let size = RECORD_SIZE.to_be_bytes();
    Ok([salt.as_slice(), &size, &[length], public, &sealed].concat())
}

/// Base64 for addresses, without the `=` of the end.
fn encode(bytes: &[u8]) -> String {
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let bits = (0..3).fold(0_usize, |bits, at| {
            (bits << 8) | usize::from(group.get(at).copied().unwrap_or_default())
        });
        for at in 0..=group.len() {
            text.push(char::from(ALPHABET[(bits >> (18 - 6 * at)) & 63]));
        }
    }
    text
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let (mut bits, mut held) = (0_u32, 0);
    for letter in text.trim_end_matches('=').bytes() {
        let value = ALPHABET.iter().position(|known| *known == letter)?;
        bits = (bits << 6) | u32::try_from(value).ok()?;
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push(u8::try_from((bits >> held) & 255).ok()?);
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey as SignedBy};
    use serde_json::Value;

    use super::*;
    use crate::infra::gateways::stub::{Stub, captured_logs};

    /// The example of RFC 8291, section 5.
    const BROWSER: &str =
        "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
    const SECRET: &str = "BTBZMqHH6r4Tts7J_aSIgg";
    const SENDER: &str = "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw";
    const SALT: &str = "DGv6ra1nlYgDCS1FRnbzlw";
    const SEALED: &str = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml\
        mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT\
        pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";

    fn gateway() -> WebPushGateway {
        let encryption = Encryption::from_hex(&"01".repeat(32)).unwrap();
        WebPushGateway::new(&encryption, "mailto:suporte@example.com".into()).unwrap()
    }

    fn subscription(endpoint: &str) -> PushSubscription {
        PushSubscription {
            endpoint: endpoint.into(),
            p256dh: BROWSER.into(),
            auth: SECRET.into(),
        }
    }

    #[test]
    fn the_example_of_the_standard_is_sealed_as_it_says() {
        let sender = PrivateKey::from_private_key(&ECDH_P256, &decode(SENDER).unwrap()).unwrap();
        let salt = decode(SALT).unwrap().try_into().unwrap();
        let message = b"When I grow up, I want to be a watermelon";
        let sealed = seal(&subscription(""), message, &sender, &salt).unwrap();
        assert_eq!(encode(&sealed), SEALED);
    }

    #[test]
    fn base64_goes_and_comes_back_for_every_length() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg"),
            (b"fo", "Zm8"),
            (b"foo", "Zm9v"),
            (&[251, 255, 254], "-__-"),
        ] {
            assert_eq!(encode(bytes), text);
            assert_eq!(decode(text).as_deref(), Some(bytes));
        }
        assert_eq!(decode("Zg==").as_deref(), Some(&b"f"[..]));
        assert_eq!(decode("a+b/"), None);
    }

    #[test]
    fn only_the_known_services_are_accepted() {
        let gateway = gateway();
        let accepts = |endpoint: &str| gateway.accepts(&subscription(endpoint));
        for known in [
            "https://fcm.googleapis.com/fcm/send/abc:def",
            "https://updates.push.services.mozilla.com/wpush/v2/abc",
            "https://web.push.apple.com/abc",
            "https://wns2-par02p.notify.windows.com/w/?token=abc",
            "https://fcm.googleapis.com:443/fcm/send/abc",
        ] {
            assert!(accepts(known), "{known}");
        }
        for refused in [
            "",
            "abc",
            "http://fcm.googleapis.com/fcm/send/abc",
            "https://fcm.googleapis.com:8443/fcm/send/abc",
            "https://fcm.googleapis.com.example.com/abc",
            "https://example.com/fcm.googleapis.com",
            "https://fcm.googleapis.com@example.com/abc",
            "https://user@fcm.googleapis.com/abc",
            "https://evil-fcm.googleapis.com/abc",
            "https://evilpush.apple.com/abc",
            "https://localhost/abc",
            "https://127.0.0.1/abc",
            "https://[::1]/abc",
            "https://169.254.169.254/latest/meta-data",
        ] {
            assert!(!accepts(refused), "{refused}");
        }
        let long = format!("https://fcm.googleapis.com/{}", "a".repeat(1024));
        assert!(!accepts(&long));

        let known = subscription("https://fcm.googleapis.com/fcm/send/abc");
        for (p256dh, auth) in [
            ("", SECRET),
            (SECRET, SECRET),
            (BROWSER, ""),
            (BROWSER, BROWSER),
            (format!("{BROWSER}==").as_str(), SECRET),
            (BROWSER, format!("{SECRET}{}", "=".repeat(100)).as_str()),
        ] {
            let (p256dh, auth) = (p256dh.into(), auth.into());
            assert!(!gateway.accepts(&PushSubscription {
                p256dh,
                auth,
                ..known.clone()
            }));
        }
    }

    /// Worked out apart from this code. If it changes, so does the key that every browser subscribed with.
    #[test]
    fn the_key_is_always_the_same_for_the_same_secret() {
        let expected = "BGo1M1QPgBqWXM9gwJkYp3m6c6V-fuBw9XLDeo5dTHwFm0uKIsBlYRr20g-k7IZE4pZXugzX8oxF97boOoDjTEs";
        assert_eq!(gateway().public_key(), expected);
        let other = Encryption::from_hex(&"02".repeat(32)).unwrap();
        let other = WebPushGateway::new(&other, String::new()).unwrap();
        assert_ne!(other.public_key(), expected);
        for wrong in [[0; 32], [255; 32]] {
            assert!(key_pair(&wrong).is_err());
        }
    }

    #[tokio::test]
    async fn the_message_goes_encrypted_and_signed_and_the_answer_says_what_to_do() {
        let gateway = gateway();
        for (status, expected) in [
            (201, PushOutcome::Sent),
            (404, PushOutcome::Gone),
            (410, PushOutcome::Gone),
            (429, PushOutcome::Later),
            (503, PushOutcome::Later),
            (403, PushOutcome::Refused),
            // Never followed: it would lead this server anywhere.
            (302, PushOutcome::Refused),
        ] {
            let stub = Stub::start([(status, Value::Null)]).await;
            let address = Url::parse(&format!("{}/secret-address", stub.url)).unwrap();
            let browser = subscription("");
            let sending = gateway.post(address, &browser, "às 14:30", Duration::MINUTE);
            let (sent, logs) = captured_logs(sending).await;
            assert_eq!(sent.unwrap(), expected, "{status}");
            if let Some(line) = logs.lines().find(|line| line.contains("push service")) {
                assert!(!line.contains("secret-address"), "{line}");
            }

            let requests = stub.requests();
            assert_eq!(requests.len(), 1);
            let request = &requests[0];
            assert_eq!(request.headers["ttl"], "60");
            assert_eq!(request.headers["content-encoding"], "aes128gcm");
            assert!(!request.raw.windows(5).any(|part| part == b"14:30"));

            let authorization = request.headers["authorization"].to_str().unwrap();
            let token = authorization.strip_prefix("vapid t=").unwrap();
            let (token, key) = token.split_once(", k=").unwrap();
            assert_eq!(key, gateway.public_key());
            let (signed, signature) = token.rsplit_once('.').unwrap();
            SignedBy::new(&ECDSA_P256_SHA256_FIXED, decode(key).unwrap())
                .verify(signed.as_bytes(), &decode(signature).unwrap())
                .unwrap();
            let claims = decode(signed.split_once('.').unwrap().1).unwrap();
            let claims: Value = serde_json::from_slice(&claims).unwrap();
            assert_eq!(claims["aud"], stub.url);
            assert_eq!(claims["sub"], "mailto:suporte@example.com");
        }
    }

    #[tokio::test]
    async fn an_address_saved_before_and_no_longer_known_is_erased_without_a_call() {
        let stub = Stub::start([(201, Value::Null)]).await;
        let sent = gateway()
            .send(&subscription(&stub.url), "às 14:30", Duration::MINUTE)
            .await;
        assert_eq!(sent, PushOutcome::Gone);
        assert!(stub.requests().is_empty());
    }
}
