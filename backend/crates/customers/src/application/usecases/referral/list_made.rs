use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    MadeReferral, MadeReferralCounts, ReferralRepository,
};

pub struct ListMadeReferralsRequest {
    pub referrer_id: Uuid,
    pub page: PageRequest,
}

pub struct ListMadeReferralsResponse {
    pub data: Vec<MadeReferral>,
    pub counts: MadeReferralCounts,
    pub meta: PageMeta,
}

pub struct ListMadeReferralsUseCase {
    referral_repository: Arc<dyn ReferralRepository>,
}

impl ListMadeReferralsUseCase {
    pub fn new(referral_repository: Arc<dyn ReferralRepository>) -> Self {
        Self {
            referral_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMadeReferralsRequest,
    ) -> Result<ListMadeReferralsResponse, UseCaseError> {
        actor.require("customer:read")?;

        let (data, counts) = self
            .referral_repository
            .list_made(actor.into(), request.referrer_id, request.page)
            .await?;

        Ok(ListMadeReferralsResponse {
            data,
            counts,
            meta: request.page.meta(counts.sent),
        })
    }
}
