use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::identity::IdentityCheck;
use crate::application::repositories::traits::platform_entry_repository::{
    PlatformEntryRepository, PlatformStanding,
};

pub struct EnterPlatformRequest {
    pub password: String,
    pub code: String,
    pub ip_subject: String,
}

pub struct EnterPlatformResponse {
    pub data: PlatformStanding,
}

pub struct EnterPlatformUseCase {
    pub entries: Arc<dyn PlatformEntryRepository>,
    pub identity: IdentityCheck,
}

impl EnterPlatformUseCase {
    pub async fn handle(
        &self,
        user: &SignedInUser,
        request: EnterPlatformRequest,
    ) -> Result<EnterPlatformResponse, UseCaseError> {
        let now = clock::now();
        let standing = self.entries.standing(user, now).await?;
        let standing = standing.ok_or(UseCaseError::NotFound("route"))?;
        // Before the password: a right one would open nothing, and a wrong one would count.
        if !standing.has_two_factor {
            return Err(UseCaseError::TwoFactorRequired);
        }
        let EnterPlatformRequest {
            password,
            code,
            ip_subject,
        } = request;
        let identity = self
            .identity
            .confirm(user, &password, Some(&code), &ip_subject, now)
            .await
            .map_err(in_this_form)?;
        let entered = self.entries.enter(&identity, now).await;
        let entered = self.identity.finish(identity, entered, now).await;
        Ok(EnterPlatformResponse {
            data: PlatformStanding {
                has_two_factor: true,
                entered_until: Some(entered.map_err(in_this_form)?),
            },
        })
    }
}

/// The field of the password has another name in the forms that change something of the login.
fn in_this_form(error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::Validation {
            field: Some(field),
            message,
        } if field == "current_password" => UseCaseError::validation("password", &message),
        other => other,
    }
}
