use std::sync::Arc;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::limits::AuthLimits;
use crate::application::ports::{HashPurpose, Secrets, Totp};
use crate::application::rate_limiter::{RateLimiter, Reservation};
use crate::application::repositories::traits::NoticeRepository;
use crate::enterprise::entities::{
    Notice, NoticeKind, RecoveryCode, SecondFactor, TwoFactor, User,
};

pub const RECOVERY_CODES: usize = 10;
const RECOVERY_CODE_LENGTH: usize = 12;
const RECOVERY: HashPurpose<'static> = HashPurpose::Code("recovery");

#[derive(Clone)]
pub struct TwoFactorCodes {
    secrets: Arc<dyn Secrets>,
    totp: Arc<dyn Totp>,
    rate_limiter: Arc<RateLimiter>,
    limits: AuthLimits,
    notice_repository: Arc<dyn NoticeRepository>,
}

impl TwoFactorCodes {
    pub fn new(
        secrets: Arc<dyn Secrets>,
        totp: Arc<dyn Totp>,
        rate_limiter: Arc<RateLimiter>,
        limits: AuthLimits,
        notice_repository: Arc<dyn NoticeRepository>,
    ) -> Self {
        Self {
            secrets,
            totp,
            rate_limiter,
            limits,
            notice_repository,
        }
    }

    pub async fn reserve_attempt(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Reservation, UseCaseError> {
        let user = user_id.to_string();
        self.rate_limiter
            .reserve(
                &[
                    (self.limits.wrong_second_factors_per_user, &user),
                    (self.limits.wrong_second_factors_per_user_per_day, &user),
                ],
                now,
            )
            .await
    }

    pub async fn release_attempt(&self, reservation: Reservation) -> Result<(), UseCaseError> {
        self.rate_limiter.release(reservation).await
    }

    pub async fn refuse_attempt(
        &self,
        user: &User,
        reservation: &Reservation,
        now: OffsetDateTime,
        refusal: UseCaseError,
    ) -> UseCaseError {
        if !reservation.is_last {
            return refusal;
        }
        match self.notify_block(user, now).await {
            Ok(()) | Err(UseCaseError::RateLimited { .. }) => refusal,
            Err(error) => error,
        }
    }

    async fn notify_block(&self, user: &User, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let _ = self
            .rate_limiter
            .reserve(
                &[(
                    self.limits.second_step_notices_per_user,
                    &user.id().to_string(),
                )],
                now,
            )
            .await?;
        self.notice_repository
            .save(&Notice::new(user, NoticeKind::SecondStepBlocked, now))
            .await
    }

    pub fn start(&self, user_id: Uuid) -> Result<(TwoFactor, String), UseCaseError> {
        let id = Uuid::now_v7();
        let secret = self.totp.generate_secret()?;
        let encrypted = self.secrets.encrypt(&secret_context(id), &secret)?;
        Ok((TwoFactor::new(id, user_id, encrypted), secret))
    }

    pub fn totp_step(
        &self,
        two_factor: &TwoFactor,
        code: &str,
        now: OffsetDateTime,
    ) -> Result<Option<i64>, UseCaseError> {
        let secret = self.secrets.decrypt(
            &secret_context(two_factor.id()),
            two_factor.encrypted_secret(),
        )?;
        self.totp.matching_step(&secret, &normalized(code), now)
    }

    pub fn find(
        &self,
        two_factor: &TwoFactor,
        code: &str,
        now: OffsetDateTime,
    ) -> Result<Option<SecondFactor>, UseCaseError> {
        if let Some(step) = self.totp_step(two_factor, code, now)? {
            return Ok(Some(SecondFactor::Totp { step }));
        }
        Ok(self
            .find_recovery_code(two_factor.unused_recovery_codes(), code)
            .map(|id| SecondFactor::RecoveryCode { id }))
    }

    pub fn find_recovery_code(&self, stored: &[RecoveryCode], code: &str) -> Option<Uuid> {
        let code = normalized(code);
        stored
            .iter()
            .find(|stored| {
                self.secrets
                    .verify(RECOVERY, &format!("{}:{code}", stored.id), &stored.hash)
            })
            .map(|stored| stored.id)
    }

    pub fn generate_recovery_codes(
        &self,
    ) -> Result<(Vec<String>, Vec<RecoveryCode>), UseCaseError> {
        let mut shown = Vec::with_capacity(RECOVERY_CODES);
        let mut stored = Vec::with_capacity(RECOVERY_CODES);
        for _ in 0..RECOVERY_CODES {
            let id = Uuid::now_v7();
            let mut code = self.secrets.generate_token()?;
            code.truncate(RECOVERY_CODE_LENGTH);
            stored.push(RecoveryCode {
                id,
                hash: self.secrets.hash(RECOVERY, &format!("{id}:{code}")),
            });
            code.insert(8, '-');
            code.insert(4, '-');
            shown.push(code);
        }
        Ok((shown, stored))
    }
}

fn secret_context(id: Uuid) -> String {
    format!("two_factors.encrypted_secret:{id}")
}

fn normalized(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;
    use time::macros::datetime;

    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryNoticeRepository, InMemoryRateLimitRepository,
    };
    use crate::infra::crypto::AwsLcTotp;
    use crate::test_support::secrets;

    fn codes() -> TwoFactorCodes {
        let limiter = RateLimiter::new(Arc::new(InMemoryRateLimitRepository::default()), secrets());
        TwoFactorCodes::new(
            secrets(),
            Arc::new(AwsLcTotp),
            Arc::new(limiter),
            AuthLimits::default(),
            Arc::new(InMemoryNoticeRepository::default()),
        )
    }

    fn enabled(started: &TwoFactor, recovery_codes: Vec<RecoveryCode>) -> TwoFactor {
        TwoFactor::restore(
            started.id(),
            started.user_id(),
            started.encrypted_secret().to_vec(),
            true,
            recovery_codes,
        )
    }

    #[test]
    fn recovery_codes_are_distinct_and_ignore_case_spaces_and_hyphens() {
        let codes = codes();
        let (started, _) = codes.start(Uuid::now_v7()).unwrap();
        let (shown, stored) = codes.generate_recovery_codes().unwrap();
        let two_factor = enabled(&started, stored.clone());

        let distinct: std::collections::HashSet<&String> = shown.iter().collect();
        assert_eq!(distinct.len(), 10);
        for (code, stored) in shown.iter().zip(&stored) {
            assert_eq!(code.len(), 14);
            assert!(!stored.hash.contains(&code.replace('-', "")));
            for typed in [
                code.clone(),
                code.to_uppercase(),
                code.replace('-', " "),
                format!(" {} ", code.replace('-', "")),
            ] {
                assert_eq!(
                    codes.find(&two_factor, &typed, clock::now()).unwrap(),
                    Some(SecondFactor::RecoveryCode { id: stored.id })
                );
            }
        }
    }

    #[tokio::test]
    async fn twenty_wrong_codes_in_a_day_block_until_midnight_and_right_ones_do_not_count() {
        let codes = codes();
        let user = Uuid::now_v7();
        let mut now = datetime!(2026-12-23 12:00 UTC);
        for _ in 0..4 {
            let right = codes.reserve_attempt(user, now).await.unwrap();
            codes.release_attempt(right).await.unwrap();
            for attempt in 1..=5 {
                let wrong = codes.reserve_attempt(user, now).await.unwrap();
                assert_eq!(wrong.is_last, attempt == 5);
            }
            now += Duration::minutes(15);
        }

        assert!(matches!(
            codes.reserve_attempt(user, now).await.err(),
            Some(UseCaseError::DailyLimitReached { .. })
        ));
        assert!(codes.reserve_attempt(Uuid::now_v7(), now).await.is_ok());
        let tomorrow = clock::next_business_day_start(now);
        assert!(codes.reserve_attempt(user, tomorrow).await.is_ok());
    }

    #[test]
    fn a_recovery_hash_is_worthless_under_another_id() {
        let codes = codes();
        let (started, _) = codes.start(Uuid::now_v7()).unwrap();
        let (shown, stored) = codes.generate_recovery_codes().unwrap();
        let moved = RecoveryCode {
            id: Uuid::now_v7(),
            hash: stored[0].hash.clone(),
        };

        let found = codes.find(&enabled(&started, vec![moved]), &shown[0], clock::now());

        assert_eq!(found.unwrap(), None);
    }

    #[test]
    fn a_secret_cannot_be_read_from_another_row() {
        let codes = codes();
        let (started, _) = codes.start(Uuid::now_v7()).unwrap();
        let swapped = TwoFactor::new(
            Uuid::now_v7(),
            started.user_id(),
            started.encrypted_secret().to_vec(),
        );

        assert!(codes.totp_step(&started, "", clock::now()).is_ok());
        assert!(codes.totp_step(&swapped, "", clock::now()).is_err());
    }
}
