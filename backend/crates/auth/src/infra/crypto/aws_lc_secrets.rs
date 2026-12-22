use aws_lc_rs::constant_time::verify_slices_are_equal;
use aws_lc_rs::{hmac, rand};
use shared_kernel::encryption::{KEY_LENGTH, key_from_hex};
use shared_kernel::{Encryption, UseCaseError};

use crate::application::ports::{HashPurpose, Secrets};

const CODES: u32 = 1_000_000;

#[derive(Clone)]
pub struct AuthKeys {
    hmac: [u8; KEY_LENGTH],
    encryption: Encryption,
}

impl AuthKeys {
    pub fn from_hex(hmac: &str, encryption: &str) -> Option<Self> {
        Some(Self {
            hmac: key_from_hex(hmac)?,
            encryption: Encryption::from_hex(encryption)?,
        })
    }

    pub fn encryption(&self) -> Encryption {
        self.encryption.clone()
    }
}

pub struct AwsLcSecrets {
    hmac: hmac::Key,
    encryption: Encryption,
}

impl AwsLcSecrets {
    pub fn new(keys: &AuthKeys) -> Self {
        Self {
            hmac: hmac::Key::new(hmac::HMAC_SHA256, &keys.hmac),
            encryption: keys.encryption(),
        }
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

    fn hash(&self, purpose: HashPurpose<'_>, value: &str) -> String {
        let (domain, name) = match purpose {
            HashPurpose::Code(name) => ("code", name),
            HashPurpose::Token(name) => ("token", name),
            HashPurpose::Flow(name) => ("flow", name),
            HashPurpose::Limit(name) => ("limit", name),
        };
        let mut context = hmac::Context::with_key(&self.hmac);
        context.update(domain.as_bytes());
        context.update(b":");
        context.update(name.as_bytes());
        context.update(&[0]);
        context.update(value.as_bytes());
        to_hex(context.sign().as_ref())
    }

    fn verify(&self, purpose: HashPurpose<'_>, value: &str, stored_hash: &str) -> bool {
        let hash = self.hash(purpose, value);
        verify_slices_are_equal(hash.as_bytes(), stored_hash.as_bytes()).is_ok()
    }

    fn encrypt(&self, context: &str, plaintext: &str) -> Result<Vec<u8>, UseCaseError> {
        self.encryption.encrypt(context, plaintext)
    }

    fn decrypt(&self, context: &str, ciphertext: &[u8]) -> Result<String, UseCaseError> {
        self.encryption.decrypt(context, ciphertext)
    }
}

fn random<const LENGTH: usize>() -> Result<[u8; LENGTH], UseCaseError> {
    let mut bytes = [0; LENGTH];
    rand::fill(&mut bytes).map_err(|_| UseCaseError::Internal("random generator failed".into()))?;
    Ok(bytes)
}

pub(super) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secrets(hmac: &str, encryption: &str) -> AwsLcSecrets {
        AwsLcSecrets::new(&AuthKeys::from_hex(&hmac.repeat(32), &encryption.repeat(32)).unwrap())
    }

    #[test]
    fn both_keys_must_be_valid() {
        let valid = "0f".repeat(32);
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
            encryption: Encryption::from_hex(&"01".repeat(32)).unwrap(),
        });
        let expected = hmac::sign(
            &hmac::Key::new(hmac::HMAC_SHA256, b"Jefe"),
            b"code:email\x00123456",
        );
        let hash = known.hash(HashPurpose::Code("email"), "123456");

        assert_eq!(hash, to_hex(expected.as_ref()));
        assert!(known.verify(HashPurpose::Code("email"), "123456", &hash));
        assert!(!known.verify(HashPurpose::Code("email"), "123457", &hash));
        assert!(!known.verify(HashPurpose::Code("phone"), "123456", &hash));
        assert!(!known.verify(HashPurpose::Code("email"), "123456", ""));
        assert_ne!(
            secrets("01", "01").hash(HashPurpose::Code("email"), "123456"),
            hash
        );
    }

    #[test]
    fn the_same_name_and_value_never_match_across_domains() {
        let secrets = secrets("01", "02");
        let purposes = [
            HashPurpose::Code("sign_up"),
            HashPurpose::Token("sign_up"),
            HashPurpose::Flow("sign_up"),
            HashPurpose::Limit("sign_up"),
        ];
        for hashed in purposes {
            let hash = secrets.hash(hashed, "123456");
            for checked in purposes {
                assert_eq!(
                    secrets.verify(checked, "123456", &hash),
                    checked == hashed,
                    "{hashed:?} {checked:?}"
                );
            }
        }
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
