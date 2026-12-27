use std::sync::Arc;

use shared_kernel::{SignedInUser, Storage, UseCaseError, clock};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::application::ports::PhotoCleaner;
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::platform_case_repository::{
    CaseFacts, PlatformCaseRepository,
};
use crate::enterprise::entities::StoredFile;
use crate::enterprise::entities::creci_check::CreciCheckState;
use crate::enterprise::value_objects::RateLimit;

/// The page draws it with 160 px, and some screens have three dots in each.
const PHOTO_WIDTH: u32 = 480;
/// Enough to read the small print of a card with the photo made larger.
const CARD_WIDTH: u32 = 2048;

/// The bytes of the profile photo and of the card, clean.
pub struct OpenPhotosUseCase {
    pub repository: Arc<dyn PlatformCaseRepository>,
    pub storage: Arc<dyn Storage>,
    pub photo_cleaner: Option<Arc<dyn PhotoCleaner>>,
    pub rate_limiter: Arc<RateLimiter>,
    pub cards_per_team_user: RateLimit,
    pub photos_per_team_user: RateLimit,
    /// One photo at a time for the whole team, from before it is read: whoever waits has no file in the memory.
    pub turn: Semaphore,
}

impl OpenPhotosUseCase {
    pub async fn profile_photo(
        &self,
        team: &SignedInUser,
        user_id: Uuid,
    ) -> Result<Vec<u8>, UseCaseError> {
        let cleaner = self.cleaner()?;
        self.count(self.photos_per_team_user, team).await?;
        let photo = self.repository.photo(user_id, team).await?;
        self.clean(cleaner, &photo, PHOTO_WIDTH).await
    }

    /// The look is recorded first, and that the photo is ready last. Without either record there is no photo; without
    /// the photo the first record stays, and proves no look.
    pub async fn card(&self, team: &SignedInUser, user_id: Uuid) -> Result<Vec<u8>, UseCaseError> {
        let cleaner = self.cleaner()?;
        self.count(self.cards_per_team_user, team).await?;
        let team_user_id = team.user_id;
        let choose = move |facts: CaseFacts| card_that_waits(facts, team_user_id);
        let (card, opened) = self
            .repository
            .record_card_opened(user_id, team, &choose)
            .await?;
        let photo = self.clean(cleaner, &card, CARD_WIDTH).await?;
        self.repository.record_card_shown(&opened).await?;
        Ok(photo)
    }

    async fn count(&self, limit: RateLimit, team: &SignedInUser) -> Result<(), UseCaseError> {
        let subject = team.user_id.to_string();
        let _ = self
            .rate_limiter
            .reserve(&[(limit, &subject)], clock::now())
            .await?;
        Ok(())
    }

    fn cleaner(&self) -> Result<&Arc<dyn PhotoCleaner>, UseCaseError> {
        self.photo_cleaner
            .as_ref()
            .ok_or_else(|| UseCaseError::Internal("no cleaner of photos".into()))
    }

    async fn clean(
        &self,
        cleaner: &Arc<dyn PhotoCleaner>,
        file: &StoredFile,
        width: u32,
    ) -> Result<Vec<u8>, UseCaseError> {
        let turn = self.turn.acquire().await;
        let _turn = turn.map_err(|_| UseCaseError::Internal("no turn for the photo".into()))?;
        let photo = self.storage.read(file.workspace_id, &file.key).await?;
        let photo =
            photo.ok_or_else(|| UseCaseError::ExternalService("a photo is not there".into()))?;
        cleaner.clean(photo, width).await
    }
}

fn card_that_waits(facts: CaseFacts, team_user_id: Uuid) -> Result<StoredFile, UseCaseError> {
    if facts.check.user_id == team_user_id {
        return Err(UseCaseError::Refused(
            "É o seu CRECI. Outra pessoa da equipe precisa conferir.".into(),
        ));
    }
    match (facts.state, facts.check.waiting) {
        (CreciCheckState::Waiting, Some(waiting)) => Ok(waiting.card),
        _ => Err(UseCaseError::Conflict("creci_check".into())),
    }
}
