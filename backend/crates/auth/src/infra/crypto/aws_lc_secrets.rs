use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::constant_time::verify_slices_are_equal;
use aws_lc_rs::{hmac, rand};
use shared_kernel::UseCaseError;

use crate::application::ports::Secrets;

const KEY_LENGTH: usize = 32;
const CODES: u32 = 1_000_000;

#[derive(Clone)]
pub struct AuthKeys {
    hmac: [u8; KEY_LENGTH],
    encryption: [u8; KEY_LENGTH],
}

impl AuthKeys {
    pub fn from_hex(hmac: &str, encryption: &str) -> Option<Self> {
        Some(Self {
            hmac: key_from_hex(hmac)?,
            encryption: key_from_hex(encryption)?,
        })
    }
}

pub struct AwsLcSecrets {
    hmac: hmac::Key,
    encryption: [u8; KEY_LENGTH],
}

impl AwsLcSecrets {
    pub fn new(keys: &AuthKeys) -> Self {
        Self {
            hmac: hmac::Key::new(hmac::HMAC_SHA256, &keys.hmac),
            encryption: keys.encryption,
        }
    }

    fn encryption_key(&self) -> Result<RandomizedNonceKey, UseCaseError> {
        RandomizedNonceKey::new(&AES_256_GCM, &self.encryption)
            .map_err(|_| UseCaseError::Internal("encryption key is unusable".into()))
    }
}

impl Secrets for AwsLcSecrets {
    fn generate_code(&self) -> Result<String, UseCaseError> {
        loop {
            let number = u32::from_be_bytes(random()?);
            if number < u32::MAX - u32::MAX % CODES {
                return Ok(format!("{:06}", number % CODES));
            }
        }
    }

    fn generate_token(&self) -> Result<String, UseCaseError> {
        Ok(to_hex(&random::<32>()?))
    }

    fn hash(&self, purpose: &str, value: &str) -> String {
        let mut context = hmac::Context::with_key(&self.hmac);
        context.update(purpose.as_bytes());
        context.update(&[0]);
        context.update(value.as_bytes());
        to_hex(context.sign().as_ref())
    }

    fn verify(&self, purpose: &str, value: &str, stored_hash: &str) -> bool {
        let hash = self.hash(purpose, value);
        verify_slices_are_equal(hash.as_bytes(), stored_hash.as_bytes()).is_ok()
    }

    fn encrypt(&self, context: &str, plaintext: &str) -> Result<Vec<u8>, UseCaseError> {
        let mut sealed = plaintext.as_bytes().to_vec();
        let nonce = self
            .encryption_key()?
            .seal_in_place_append_tag(Aad::from(context.as_bytes()), &mut sealed)
            .map_err(|_| UseCaseError::Internal("encryption failed".into()))?;
        Ok([nonce.as_ref().as_slice(), &sealed].concat())
    }

    fn decrypt(&self, context: &str, ciphertext: &[u8]) -> Result<String, UseCaseError> {
        let failed = || UseCaseError::Internal("decryption failed".into());
        let (nonce, sealed) = ciphertext
            .split_first_chunk::<NONCE_LEN>()
            .ok_or_else(failed)?;
        let mut sealed = sealed.to_vec();
        let plaintext = self
            .encryption_key()?
            .open_in_place(
                Nonce::from(nonce),
                Aad::from(context.as_bytes()),
                &mut sealed,
            )
            .map_err(|_| failed())?;
        String::from_utf8(plaintext.to_vec()).map_err(|_| failed())
    }
}

fn random<const LENGTH: usize>() -> Result<[u8; LENGTH], UseCaseError> {
    let mut bytes = [0; LENGTH];
    rand::fill(&mut bytes).map_err(|_| UseCaseError::Internal("random generator failed".into()))?;
    Ok(bytes)
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn key_from_hex(value: &str) -> Option<[u8; KEY_LENGTH]> {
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

    fn secrets(hmac: &str, encryption: &str) -> AwsLcSecrets {
        AwsLcSecrets::new(&AuthKeys::from_hex(&hmac.repeat(32), &encryption.repeat(32)).unwrap())
    }

    #[test]
    fn keys_are_exactly_32_bytes_in_hexadecimal() {
        let valid = "0f".repeat(32);
        assert_eq!(key_from_hex(&valid), Some([15; 32]));
        for invalid in ["", "0f", &"0f".repeat(33), &"zz".repeat(32), &valid[1..]] {
            assert!(AuthKeys::from_hex(&valid, invalid).is_none(), "{invalid}");
            assert!(AuthKeys::from_hex(invalid, &valid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn hash_is_hmac_sha256_bound_to_key_and_purpose() {
        let mut key = [0; 32];
        key[..4].copy_from_slice(b"Jefe");
        let known = AwsLcSecrets::new(&AuthKeys {
            hmac: key,
            encryption: key,
        });
        let expected = hmac::sign(
            &hmac::Key::new(hmac::HMAC_SHA256, b"Jefe"),
            b"code\x00123456",
        );
        let hash = known.hash("code", "123456");

        assert_eq!(hash, to_hex(expected.as_ref()));
        assert!(known.verify("code", "123456", &hash));
        assert!(!known.verify("code", "123457", &hash));
        assert!(!known.verify("token", "123456", &hash));
        assert!(!known.verify("code", "123456", ""));
        assert_ne!(secrets("01", "01").hash("code", "123456"), hash);
    }

    #[test]
    fn encryption_round_trips_and_refuses_another_key_context_or_altered_bytes() {
        let owner = secrets("01", "02");
        let sealed = owner.encrypt("totp:user-1", "segredo").unwrap();
        let mut altered = sealed.clone();
        *altered.last_mut().unwrap() ^= 1;

        assert_eq!(owner.decrypt("totp:user-1", &sealed).unwrap(), "segredo");
        assert_ne!(owner.encrypt("totp:user-1", "segredo").unwrap(), sealed);
        assert!(!sealed.windows(7).any(|window| window == b"segredo"));
        assert!(owner.decrypt("totp:user-2", &sealed).is_err());
        assert!(owner.decrypt("totp:user-1", &altered).is_err());
        assert!(owner.decrypt("totp:user-1", &sealed[..5]).is_err());
        assert!(secrets("01", "03").decrypt("totp:user-1", &sealed).is_err());
    }

    #[test]
    fn codes_have_six_digits_and_tokens_do_not_repeat() {
        let secrets = secrets("01", "02");
        for _ in 0..200 {
            let code = secrets.generate_code().unwrap();
            assert_eq!(code.len(), 6);
            assert!(code.bytes().all(|b| b.is_ascii_digit()));
        }
        let token = secrets.generate_token().unwrap();
        assert_eq!(token.len(), 64);
        assert_ne!(token, secrets.generate_token().unwrap());
    }
}
