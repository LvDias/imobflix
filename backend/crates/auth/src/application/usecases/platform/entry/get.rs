use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::repositories::traits::platform_entry_repository::{
    PlatformEntryRepository, PlatformStanding,
};

pub struct GetPlatformEntryResponse {
    pub data: PlatformStanding,
}

pub struct GetPlatformEntryUseCase {
    pub entries: Arc<dyn PlatformEntryRepository>,
}

impl GetPlatformEntryUseCase {
    pub async fn handle(
        &self,
        user: &SignedInUser,
    ) -> Result<GetPlatformEntryResponse, UseCaseError> {
        let standing = self.entries.standing(user, clock::now()).await?;
        let data = standing.ok_or(UseCaseError::NotFound("route"))?;
        Ok(GetPlatformEntryResponse { data })
    }
}
