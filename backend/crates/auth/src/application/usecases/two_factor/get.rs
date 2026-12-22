use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError};

use crate::application::repositories::traits::TwoFactorRepository;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TwoFactorStatus {
    pub enabled: bool,
    pub recovery_codes_left: u64,
}

pub struct GetTwoFactorResponse {
    pub data: TwoFactorStatus,
}

pub struct GetTwoFactorUseCase {
    two_factor_repository: Arc<dyn TwoFactorRepository>,
}

impl GetTwoFactorUseCase {
    pub fn new(two_factor_repository: Arc<dyn TwoFactorRepository>) -> Self {
        Self {
            two_factor_repository,
        }
    }

    pub async fn handle(&self, user: &SignedInUser) -> Result<GetTwoFactorResponse, UseCaseError> {
        let two_factor = self
            .two_factor_repository
            .find_by_user_id(user.user_id)
            .await?
            .filter(|two_factor| two_factor.is_enabled());
        Ok(GetTwoFactorResponse {
            data: two_factor.map_or_else(TwoFactorStatus::default, |two_factor| TwoFactorStatus {
                enabled: true,
                recovery_codes_left: two_factor.unused_recovery_codes().len() as u64,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::two_factor::fixture::Fixture;

    #[tokio::test]
    async fn a_setup_not_confirmed_is_still_off() {
        let fixture = Fixture::new();
        let use_case = GetTwoFactorUseCase::new(fixture.two_factors.clone());
        let user = fixture.signed_in();
        assert!(!use_case.handle(&user).await.unwrap().data.enabled);

        fixture.start().await;
        assert!(!use_case.handle(&user).await.unwrap().data.enabled);

        fixture.enable().await;
        assert_eq!(
            use_case.handle(&user).await.unwrap().data,
            TwoFactorStatus {
                enabled: true,
                recovery_codes_left: 10
            }
        );
    }
}
