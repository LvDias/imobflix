use std::sync::Arc;

use aws_lc_rs::encoding::AsDer;
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use shared_kernel::{SignedInUser, UseCaseError};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::aws_lc_secrets::{key_from_hex, to_hex};

const KEY_ID_BYTES: usize = 8;

pub const ACCESS_TOKEN_LIFETIME: Duration = Duration::minutes(15);

#[derive(Clone)]
pub struct AccessTokenKeys {
    signing: Arc<SigningKey>,
    verifying: Arc<Vec<VerifyingKey>>,
}

struct SigningKey {
    id: String,
    key: EncodingKey,
}

struct VerifyingKey {
    id: String,
    key: DecodingKey,
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: Uuid,
    sid: Uuid,
    iat: i64,
    exp: i64,
}

impl AccessTokenKeys {
    pub fn from_hex(current: &str, previous: Option<&str>) -> Option<Self> {
        let (signing, verifying) = key_pair(current)?;
        let mut keys = vec![verifying];
        if let Some(previous) = previous {
            keys.push(key_pair(previous)?.1);
        }
        Some(Self {
            signing: Arc::new(signing),
            verifying: Arc::new(keys),
        })
    }

    pub fn issue(&self, user: SignedInUser, now: OffsetDateTime) -> Result<String, UseCaseError> {
        let header = Header {
            kid: Some(self.signing.id.clone()),
            ..Header::new(Algorithm::EdDSA)
        };
        let claims = Claims {
            sub: user.user_id,
            sid: user.session_id,
            iat: now.unix_timestamp(),
            exp: (now + ACCESS_TOKEN_LIFETIME).unix_timestamp(),
        };
        jsonwebtoken::encode(&header, &claims, &self.signing.key)
            .map_err(|_| UseCaseError::Internal("access token signing failed".into()))
    }

    pub fn read(&self, token: &str, now: OffsetDateTime) -> Option<SignedInUser> {
        let id = jsonwebtoken::decode_header(token).ok()?.kid?;
        let key = self.verifying.iter().find(|key| key.id == id)?;
        let mut validation = Validation::new(Algorithm::EdDSA);
        validation.validate_exp = false;
        let claims = jsonwebtoken::decode::<Claims>(token, &key.key, &validation)
            .ok()?
            .claims;
        (now.unix_timestamp() < claims.exp).then_some(SignedInUser {
            user_id: claims.sub,
            session_id: claims.sid,
        })
    }
}

fn key_pair(seed: &str) -> Option<(SigningKey, VerifyingKey)> {
    let pair = Ed25519KeyPair::from_seed_unchecked(&key_from_hex(seed)?).ok()?;
    let public = pair.public_key().as_ref();
    let id = to_hex(public.get(..KEY_ID_BYTES)?);
    let document = pair.to_pkcs8v1().ok()?;
    Some((
        SigningKey {
            id: id.clone(),
            key: EncodingKey::from_ed_der(document.as_ref()),
        },
        VerifyingKey {
            id,
            key: DecodingKey::from_ed_der(public),
        },
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::clock;

    use super::*;

    fn keys(current: &str, previous: Option<&str>) -> AccessTokenKeys {
        AccessTokenKeys::from_hex(
            &current.repeat(32),
            previous.map(|key| key.repeat(32)).as_deref(),
        )
        .unwrap()
    }

    fn user() -> SignedInUser {
        SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        }
    }

    #[test]
    fn a_token_lasts_15_minutes_and_carries_the_key_id() {
        let keys = keys("0a", None);
        let (user, now) = (user(), clock::now());
        let token = keys.issue(user, now).unwrap();
        let header = jsonwebtoken::decode_header(&token).unwrap();

        assert_eq!(header.alg, Algorithm::EdDSA);
        assert_eq!(header.kid.as_deref(), Some(keys.signing.id.as_str()));
        assert_eq!(keys.read(&token, now), Some(user));
        let almost = now + ACCESS_TOKEN_LIFETIME - Duration::SECOND;
        assert_eq!(keys.read(&token, almost), Some(user));
        assert_eq!(keys.read(&token, now + ACCESS_TOKEN_LIFETIME), None);
    }

    #[test]
    fn altered_unsigned_and_foreign_tokens_are_refused() {
        let keys = keys("0a", None);
        let now = clock::now();
        let token = keys.issue(user(), now).unwrap();
        let other = keys.issue(user(), now).unwrap();
        let parts: Vec<&str> = token.split('.').collect();
        let other_parts: Vec<&str> = other.split('.').collect();
        let claims =
            json!({ "sub": Uuid::now_v7(), "sid": Uuid::now_v7(), "iat": 0, "exp": i64::MAX });
        let public = Ed25519KeyPair::from_seed_unchecked(&[10; 32]).unwrap();
        let hmac = jsonwebtoken::encode(
            &Header {
                kid: Some(keys.signing.id.clone()),
                ..Header::new(Algorithm::HS256)
            },
            &claims,
            &EncodingKey::from_secret(public.public_key().as_ref()).unwrap(),
        )
        .unwrap();
        let unsigned_header = "eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0";
        let without_kid =
            jsonwebtoken::encode(&Header::new(Algorithm::EdDSA), &claims, &keys.signing.key)
                .unwrap();
        let foreign = self::keys("0b", None).issue(user(), now).unwrap();
        let forged_kid = jsonwebtoken::encode(
            &Header {
                kid: Some(keys.signing.id.clone()),
                ..Header::new(Algorithm::EdDSA)
            },
            &claims,
            &self::keys("0b", None).signing.key,
        )
        .unwrap();

        for refused in [
            format!("{}.{}.{}", parts[0], other_parts[1], parts[2]),
            format!("{}.{}.", parts[0], parts[1]),
            format!("{unsigned_header}.{}.", parts[1]),
            hmac,
            without_kid,
            foreign,
            forged_kid,
            String::new(),
            "a.b.c".to_string(),
        ] {
            assert_eq!(keys.read(&refused, now), None, "{refused}");
        }
    }

    #[test]
    fn after_a_rotation_new_tokens_use_the_new_key_and_old_ones_still_work() {
        let now = clock::now();
        let (before, after) = (keys("0a", None), keys("0b", Some("0a")));
        let old = before.issue(user(), now).unwrap();
        let new = after.issue(user(), now).unwrap();
        let kid = |token: &str| jsonwebtoken::decode_header(token).unwrap().kid;

        assert_ne!(kid(&old), kid(&new));
        assert!(after.read(&old, now).is_some());
        assert!(after.read(&old, now + ACCESS_TOKEN_LIFETIME).is_none());
        assert!(after.read(&new, now).is_some());
        assert!(before.read(&new, now).is_none());
        assert!(keys("0b", None).read(&old, now).is_none());
    }

    #[test]
    fn keys_are_32_bytes_in_hexadecimal() {
        let valid = "0a".repeat(32);
        assert!(AccessTokenKeys::from_hex("", None).is_none());
        assert!(AccessTokenKeys::from_hex(&valid, Some("0a")).is_none());
    }
}
