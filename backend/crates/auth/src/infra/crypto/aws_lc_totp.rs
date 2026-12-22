use aws_lc_rs::constant_time::verify_slices_are_equal;
use aws_lc_rs::{hmac, rand};
use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use crate::application::ports::Totp;

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const SECRET_LENGTH: usize = 32;
const STEP_SECONDS: i64 = 30;
const CODES: u32 = 1_000_000;

pub struct AwsLcTotp;

impl Totp for AwsLcTotp {
    fn generate_secret(&self) -> Result<String, UseCaseError> {
        let mut bytes = [0; SECRET_LENGTH];
        rand::fill(&mut bytes)
            .map_err(|_| UseCaseError::Internal("random generator failed".into()))?;
        Ok(bytes
            .iter()
            .map(|byte| char::from(BASE32[usize::from(byte % 32)]))
            .collect())
    }

    fn matching_step(
        &self,
        secret: &str,
        code: &str,
        now: OffsetDateTime,
    ) -> Result<Option<i64>, UseCaseError> {
        let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &decode(secret)?);
        let current = now.unix_timestamp().div_euclid(STEP_SECONDS);
        Ok([current, current - 1, current + 1]
            .into_iter()
            .find(|step| {
                verify_slices_are_equal(code_at(&key, *step).as_bytes(), code.as_bytes()).is_ok()
            }))
    }
}

#[cfg(test)]
impl AwsLcTotp {
    pub fn code(secret: &str, step: i64) -> String {
        let key = hmac::Key::new(
            hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
            &decode(secret).unwrap(),
        );
        code_at(&key, step)
    }
}

fn decode(secret: &str) -> Result<Vec<u8>, UseCaseError> {
    let invalid = || UseCaseError::Internal("invalid TOTP secret".into());
    if secret.is_empty() || !secret.len().is_multiple_of(8) {
        return Err(invalid());
    }
    let mut bytes = Vec::with_capacity(secret.len() / 8 * 5);
    for group in secret.as_bytes().chunks(8) {
        let mut bits = 0_u64;
        for character in group {
            let digit = BASE32
                .iter()
                .position(|candidate| candidate == character)
                .ok_or_else(invalid)?;
            bits = bits << 5 | digit as u64;
        }
        bytes.extend_from_slice(&bits.to_be_bytes()[3..]);
    }
    Ok(bytes)
}

fn code_at(key: &hmac::Key, step: i64) -> String {
    let tag = hmac::sign(key, &step.to_be_bytes());
    let digest = tag.as_ref();
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    let number = digest[offset..offset + 4]
        .iter()
        .fold(0_u32, |number, byte| number << 8 | u32::from(*byte))
        & 0x7fff_ffff;
    format!("{:06}", number % CODES)
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;

    const RFC_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    fn at(timestamp: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(timestamp).unwrap()
    }

    #[test]
    fn matches_the_vectors_of_rfc_6238() {
        assert_eq!(decode(RFC_SECRET).unwrap(), b"12345678901234567890");
        for (timestamp, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
            (20_000_000_000, "353130"),
        ] {
            let step = AwsLcTotp.matching_step(RFC_SECRET, code, at(timestamp));
            assert_eq!(step.unwrap(), Some(timestamp / 30), "{timestamp}");
        }
    }

    #[test]
    fn a_code_is_accepted_one_step_early_or_late_and_no_further() {
        let code_time = at(1_234_567_890);
        let step = 1_234_567_890 / 30;
        for (seconds, expected) in [
            (-31, None),
            (-30, Some(step)),
            (0, Some(step)),
            (59, Some(step)),
            (60, None),
        ] {
            let now = code_time + Duration::seconds(seconds);
            let found = AwsLcTotp.matching_step(RFC_SECRET, "005924", now).unwrap();
            assert_eq!(found, expected, "{seconds}");
        }
        for wrong in ["", "5924", "005925", "0059240"] {
            let found = AwsLcTotp.matching_step(RFC_SECRET, wrong, code_time);
            assert_eq!(found.unwrap(), None, "{wrong}");
        }
    }

    #[test]
    fn generated_secrets_have_160_bits_and_differ() {
        let secret = AwsLcTotp.generate_secret().unwrap();
        assert_eq!(decode(&secret).unwrap().len(), 20);
        assert_ne!(secret, AwsLcTotp.generate_secret().unwrap());
        for invalid in ["", "ABC", "abcdefgh", "ABCDEFG1"] {
            assert!(decode(invalid).is_err(), "{invalid}");
        }
    }
}
