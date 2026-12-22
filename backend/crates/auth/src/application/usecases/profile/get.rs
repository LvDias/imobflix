use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError};

use super::{ProfileView, view};
use crate::application::repositories::traits::ProfileRepository;

pub struct GetProfileRequest;

pub struct GetProfileResponse {
    pub data: ProfileView,
}

pub struct GetProfileUseCase {
    profile_repository: Arc<dyn ProfileRepository>,
    storage: Arc<dyn Storage>,
}

impl GetProfileUseCase {
    pub fn new(profile_repository: Arc<dyn ProfileRepository>, storage: Arc<dyn Storage>) -> Self {
        Self {
            profile_repository,
            storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetProfileRequest,
    ) -> Result<GetProfileResponse, UseCaseError> {
        let data = view(&self.profile_repository, &self.storage, actor).await?;
        Ok(GetProfileResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{fixture, stranger};
    use super::*;

    #[tokio::test]
    async fn a_person_reads_only_the_own_profile() {
        let fixture = fixture();
        let use_case = GetProfileUseCase::new(fixture.repository.clone(), fixture.storage.clone());

        let own = use_case
            .handle(&fixture.actor, GetProfileRequest)
            .await
            .unwrap()
            .data;
        let name = &own.profile.identification().full_name;
        assert_eq!(name.as_deref(), Some("Ana Inventada"));
        assert_eq!(own.photo_url, None);

        let error = use_case
            .handle(&stranger(), GetProfileRequest)
            .await
            .err()
            .unwrap();
        assert_eq!(error.status().as_u16(), 404);
    }
}
