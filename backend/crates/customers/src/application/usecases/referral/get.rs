use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{ReferralRepository, ShownReferral};

pub struct GetReferralRequest {
    pub contact_id: Uuid,
}

pub struct GetReferralResponse {
    pub data: Option<ShownReferral>,
    /// None when that person is not in the account any more.
    pub recorded_by: Option<String>,
}

pub struct GetReferralUseCase {
    referral_repository: Arc<dyn ReferralRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl GetReferralUseCase {
    pub fn new(
        referral_repository: Arc<dyn ReferralRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            referral_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetReferralRequest,
    ) -> Result<GetReferralResponse, UseCaseError> {
        actor.require("customer:read")?;

        let data = self
            .referral_repository
            .find(actor.into(), request.contact_id)
            .await?;
        let recorded_by = match &data {
            Some(ShownReferral::Whole(referral)) => {
                let members = self.members.list(actor.workspace_id()).await?;
                members
                    .into_iter()
                    .find(|member| member.user_id == referral.recorded_by)
                    .map(|member| member.name)
            }
            _ => None,
        };

        Ok(GetReferralResponse { data, recorded_by })
    }
}
