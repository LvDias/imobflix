use std::sync::Arc;

use shared_kernel::{SignedInUser, Storage, UseCaseError, clock};
use time::OffsetDateTime;
use tokio::time::timeout;

use super::file::{self, Images, StoredImage};
use super::held_until;
use crate::application::copy_slots::{CopySlot, CopySlots};
use crate::application::current_password::CurrentPasswordCheck;
use crate::application::ports::{OwnDashboards, OwnRecords};
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::{
    DataCopy, OwnDataRepository, ProfileRepository, TwoFactorRepository, UserRepository,
};
use crate::application::two_factor_codes::TwoFactorCodes;
use crate::enterprise::entities::{
    PersonEvent, PersonEventKind, Profile, SecondFactor, StoredFile, TwoFactor, User,
};
use crate::enterprise::value_objects::{ProfileFile, RateLimit};

pub struct DownloadOwnDataRequest {
    pub current_password: String,
    pub code: String,
    pub ip_subject: String,
}

pub struct OwnDataCopy {
    pub archive: Vec<u8>,
    pub slot: CopySlot,
}

pub struct DownloadOwnDataUseCase {
    pub user_repository: Arc<dyn UserRepository>,
    pub two_factor_repository: Arc<dyn TwoFactorRepository>,
    pub profile_repository: Arc<dyn ProfileRepository>,
    pub own_data_repository: Arc<dyn OwnDataRepository>,
    pub own_dashboards: Option<Arc<dyn OwnDashboards>>,
    pub own_records: Option<Arc<dyn OwnRecords>>,
    pub storage: Arc<dyn Storage>,
    pub current_password: CurrentPasswordCheck,
    pub codes: TwoFactorCodes,
    pub rate_limiter: Arc<RateLimiter>,
    pub copies_per_user: RateLimit,
    pub slots: Arc<CopySlots>,
    pub images_within: std::time::Duration,
}

impl DownloadOwnDataUseCase {
    pub async fn handle(
        &self,
        signed_in: &SignedInUser,
        request: DownloadOwnDataRequest,
    ) -> Result<OwnDataCopy, UseCaseError> {
        let user = self
            .user_repository
            .find_by_id(signed_in.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        let two_factor = self
            .two_factor_repository
            .find_by_user_id(user.id())
            .await?
            .filter(TwoFactor::is_enabled);
        let now = clock::now();
        let repository = self.own_data_repository.as_ref();
        let held = held_until(repository, user.id(), now).await?;
        if let Some(available_at) = held {
            return Err(on_hold(available_at, now));
        }
        let password = self
            .current_password
            .check(&user, &request.current_password, &request.ip_subject)
            .await;
        let Some(two_factor) = two_factor else {
            password?;
            return self
                .copy(signed_in, &user, None, &request.ip_subject, now)
                .await?
                .ok_or_else(CurrentPasswordCheck::wrong);
        };
        let password_matches = match password {
            Ok(()) => true,
            Err(UseCaseError::Validation { .. }) => false,
            Err(error) => return Err(error),
        };
        let attempt = self.codes.reserve_attempt(user.id(), now).await?;
        let factor = self
            .codes
            .find(&two_factor, &request.code, now)?
            .filter(|_| password_matches);
        let copy = match factor {
            Some(factor) => {
                let factor = Some((&two_factor, factor));
                self.copy(signed_in, &user, factor, &request.ip_subject, now)
                    .await
            }
            None => Ok(None),
        };
        match copy {
            Ok(None) => Err(self
                .codes
                .refuse_attempt(&user, &attempt, now, refused())
                .await),
            copy => {
                self.codes.release_attempt(attempt).await?;
                copy?.ok_or_else(refused)
            }
        }
    }

    /// `None` when the password changed or the code was spent meanwhile. Only a copy that goes out counts.
    async fn copy(
        &self,
        signed_in: &SignedInUser,
        user: &User,
        factor: Option<(&TwoFactor, SecondFactor)>,
        ip_subject: &str,
        now: OffsetDateTime,
    ) -> Result<Option<OwnDataCopy>, UseCaseError> {
        let slot = self.slots.take(user.id(), ip_subject)?;
        let reservation = self
            .rate_limiter
            .reserve(&[(self.copies_per_user, &user.id().to_string())], now)
            .await
            .map_err(limit_reached)?;
        let copy = self.build_and_record(signed_in, user, factor, now).await;
        if !matches!(copy, Ok(Some(_))) {
            self.rate_limiter.release(reservation).await?;
        }
        Ok(copy?.map(|archive| OwnDataCopy { archive, slot }))
    }

    async fn build_and_record(
        &self,
        signed_in: &SignedInUser,
        user: &User,
        factor: Option<(&TwoFactor, SecondFactor)>,
        now: OffsetDateTime,
    ) -> Result<Option<Vec<u8>>, UseCaseError> {
        let data = self.own_data_repository.read(user.id(), now).await?;
        let profile = self.profile_repository.find_by_user_id(user.id()).await?;
        let (mut data, profile) = data.zip(profile).ok_or(UseCaseError::Unauthorized)?;
        if let Some(dashboards) = &self.own_dashboards {
            data.dashboards = dashboards.of(user.id()).await?;
        }
        if let Some(records) = &self.own_records {
            data.of_other_modules = records.of(user.id()).await?;
        }
        let images = timeout(self.images_within, self.images(&profile))
            .await
            .map_err(|_| UseCaseError::ExternalService("the images took too long".into()))??;
        let archive = file::build(&data, &profile, images, signed_in.session_id, now)?;

        let mut kinds = vec![PersonEventKind::DataDownloaded];
        if let Some((_, SecondFactor::RecoveryCode { .. })) = factor {
            kinds.insert(0, PersonEventKind::RecoveryCodeUsed);
        }
        let event = |kind| PersonEvent::by(signed_in, kind, now);
        let recorded = self
            .own_data_repository
            .record(DataCopy {
                user,
                second_factor: factor.map(|(two_factor, factor)| (two_factor.id(), factor)),
                events: kinds.into_iter().map(event).collect(),
                at: now,
            })
            .await?;
        Ok(recorded.then_some(archive))
    }

    async fn images(&self, profile: &Profile) -> Result<Images, UseCaseError> {
        Ok(Images {
            photo: self.image(profile.file(ProfileFile::Photo)).await?,
            creci_card: self.image(profile.file(ProfileFile::CreciCard)).await?,
        })
    }

    async fn image(&self, stored: Option<&StoredFile>) -> Result<StoredImage, UseCaseError> {
        let Some(stored) = stored else {
            return Ok(StoredImage::NotSent);
        };
        let bytes = self.storage.read(stored.workspace_id, &stored.key).await?;
        Ok(match bytes {
            Some(bytes) => StoredImage::Found {
                key: stored.key.clone(),
                bytes,
            },
            None => StoredImage::Missing,
        })
    }
}

fn refused() -> UseCaseError {
    UseCaseError::Validation {
        field: None,
        message: "Senha ou código incorretos.".into(),
    }
}

pub fn on_hold(available_at: OffsetDateTime, now: OffsetDateTime) -> UseCaseError {
    UseCaseError::LimitReached {
        code: "data_copy_on_hold",
        message: format!(
            "Disponível a partir de {}. Sua senha, e-mail ou celular mudou há pouco, e esperamos um dia para proteger os seus dados.",
            clock::written_business_time(available_at)
        ),
        retry_after: Some(available_at - now),
    }
}

fn limit_reached(error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::DailyLimitReached { retry_after } => UseCaseError::LimitReached {
            code: "data_copy_limit",
            message:
                "Você já baixou os seus dados hoje o número máximo de vezes. Tente de novo amanhã."
                    .into(),
            retry_after: Some(retry_after),
        },
        error => error,
    }
}
