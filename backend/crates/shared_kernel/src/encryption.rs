use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;

use crate::UseCaseError;

pub const KEY_LENGTH: usize = 32;
const KEY_VERSION: u8 = 1;
const SEARCH_KEY: &[u8] = b"imobflix search hash v1";

#[derive(Clone)]
pub struct Encryption {
    key: [u8; KEY_LENGTH],
}

impl Encryption {
    pub fn from_hex(key: &str) -> Option<Self> {
        key_from_hex(key).map(|key| Self { key })
    }

    pub fn encrypt(&self, context: &str, plaintext: &str) -> Result<Vec<u8>, UseCaseError> {
        let mut sealed = plaintext.as_bytes().to_vec();
        let nonce = self
            .key()?
            .seal_in_place_append_tag(Aad::from(context.as_bytes()), &mut sealed)
            .map_err(|_| UseCaseError::Internal("encryption failed".into()))?;
        Ok([&[KEY_VERSION], nonce.as_ref().as_slice(), &sealed].concat())
    }

    pub fn decrypt(&self, context: &str, ciphertext: &[u8]) -> Result<String, UseCaseError> {
        let failed = || UseCaseError::Internal("decryption failed".into());
        let (nonce, sealed) = ciphertext
            .strip_prefix(&[KEY_VERSION])
            .and_then(<[u8]>::split_first_chunk::<NONCE_LEN>)
            .ok_or_else(failed)?;
        let mut sealed = sealed.to_vec();
        let plaintext = self
            .key()?
            .open_in_place(
                Nonce::from(nonce),
                Aad::from(context.as_bytes()),
                &mut sealed,
            )
            .map_err(|_| failed())?;
        String::from_utf8(plaintext.to_vec()).map_err(|_| failed())
    }

    /// Finds an equal value without reading any. The key comes from the encryption key, and is
    /// another one.
    pub fn search_hash(&self, context: &str, value: &str) -> Vec<u8> {
        let key = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, &self.key), SEARCH_KEY);
        let mut hash = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, key.as_ref()));
        for part in [context.as_bytes(), &[0], value.as_bytes()] {
            hash.update(part);
        }
        hash.sign().as_ref().to_vec()
    }

    /// To compare a value without keeping it. Each context has a key of its own, apart from the one that encrypts.
    pub fn fingerprint(&self, context: &str, value: &str) -> Vec<u8> {
        let keyed = |key: &[u8], message: &str| {
            hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), message.as_bytes())
        };
        keyed(keyed(&self.key, context).as_ref(), value)
            .as_ref()
            .to_vec()
    }

    fn key(&self) -> Result<RandomizedNonceKey, UseCaseError> {
        RandomizedNonceKey::new(&AES_256_GCM, &self.key)
            .map_err(|_| UseCaseError::Internal("encryption key is unusable".into()))
    }
}

pub fn key_from_hex(value: &str) -> Option<[u8; KEY_LENGTH]> {
    let digits: Vec<u8> = value
        .chars()
        .map(|c| c.to_digit(16).and_then(|digit| u8::try_from(digit).ok()))
        .collect::<Option<_>>()?;
    let bytes: Vec<u8> = digits
        .chunks(2)
        .map(|pair| pair.iter().fold(0, |byte, digit| byte << 4 | digit))
        .collect();
    (digits.len() == KEY_LENGTH * 2)
        .then(|| bytes.try_into().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encryption(key: &str) -> Encryption {
        Encryption::from_hex(&key.repeat(32)).unwrap()
    }

    #[test]
    fn keys_are_exactly_32_bytes_in_hexadecimal() {
        let valid = "0f".repeat(32);
        assert_eq!(key_from_hex(&valid), Some([15; 32]));
        for invalid in ["", "0f", &"0f".repeat(33), &"zz".repeat(32), &valid[1..]] {
            assert!(Encryption::from_hex(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn ciphertext_starts_with_the_key_version_and_unknown_versions_are_refused() {
        let encryption = encryption("02");
        let mut sealed = encryption.encrypt("totp:user-1", "segredo").unwrap();
        assert_eq!(sealed[0], 1);
        assert_eq!(sealed.len(), 1 + NONCE_LEN + "segredo".len() + 16);

        for version in [0, 2, 255] {
            sealed[0] = version;
            assert!(encryption.decrypt("totp:user-1", &sealed).is_err());
        }
        assert!(encryption.decrypt("totp:user-1", &sealed[1..]).is_err());
        assert!(encryption.decrypt("totp:user-1", &[]).is_err());
    }

    #[test]
    fn the_search_hash_is_the_same_only_for_the_same_key_context_and_value() {
        let hash = encryption("02").search_hash("account-1", "12345");
        assert_eq!(hash.len(), 32);
        assert_eq!(hash, encryption("02").search_hash("account-1", "12345"));
        assert_ne!(hash, encryption("03").search_hash("account-1", "12345"));
        assert_ne!(hash, encryption("02").search_hash("account-2", "12345"));
        assert_ne!(hash, encryption("02").search_hash("account-1", "12346"));
        assert_ne!(hash, encryption("02").search_hash("account-112345", ""));
    }

    #[test]
    fn a_fingerprint_is_the_same_only_for_the_same_key_context_and_value() {
        let of =
            |key: &str, context: &str, value: &str| encryption(key).fingerprint(context, value);
        let one = of("02", "account-1", "52998224725");
        assert_eq!(one.len(), 32);
        assert_eq!(one, of("02", "account-1", "52998224725"));
        for other in [
            of("03", "account-1", "52998224725"),
            of("02", "account-2", "52998224725"),
            of("02", "account-1", "52998224726"),
        ] {
            assert_ne!(one, other);
        }
    }

    #[test]
    fn encryption_round_trips_and_refuses_another_key_context_or_altered_bytes() {
        let owner = encryption("02");
        let sealed = owner.encrypt("totp:user-1", "segredo").unwrap();
        let mut altered = sealed.clone();
        *altered.last_mut().unwrap() ^= 1;

        assert_eq!(owner.decrypt("totp:user-1", &sealed).unwrap(), "segredo");
        assert_ne!(owner.encrypt("totp:user-1", "segredo").unwrap(), sealed);
        assert!(!sealed.windows(7).any(|window| window == b"segredo"));
        assert!(owner.decrypt("totp:user-2", &sealed).is_err());
        assert!(owner.decrypt("totp:user-1", &altered).is_err());
        assert!(owner.decrypt("totp:user-1", &sealed[..5]).is_err());
        assert!(encryption("03").decrypt("totp:user-1", &sealed).is_err());
    }
}
