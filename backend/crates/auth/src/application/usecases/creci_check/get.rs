use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;

use crate::application::repositories::traits::creci_check_repository::{
    CreciCheckRecord, CreciCheckRepository,
};
use crate::enterprise::entities::Profile;
use crate::enterprise::entities::creci_check::{
    CheckedData, CreciCheckAnswer, CreciCheckEvent, CreciCheckState, Reason, missing_to_ask,
};
use crate::enterprise::value_objects::ProfileFile;

/// What the person reads of their own check.
pub struct CreciCheckView {
    pub state: CreciCheckState,
    pub is_barred: bool,
    pub since: Option<OffsetDateTime>,
    pub reason: Option<Reason>,
    pub missing: Vec<&'static str>,
    pub events: Vec<CreciCheckEvent>,
}

impl CreciCheckView {
    pub fn new(profile: &Profile, record: Option<CreciCheckRecord>) -> Self {
        let missing = missing_to_ask(profile);
        let Some(CreciCheckRecord { check, events }) = record else {
            return Self {
                state: CreciCheckState::NotAsked,
                is_barred: false,
                since: None,
                reason: None,
                missing,
                events: Vec::new(),
            };
        };
        let said = CheckedData::of(profile);
        let state = check.state(said.as_ref(), profile.file(ProfileFile::CreciCard));
        let decision = check.decision.as_ref();
        let asked_at = check.waiting.as_ref().map(|waiting| waiting.asked_at);
        let reason = match state {
            CreciCheckState::Refused | CreciCheckState::Suspended => {
                decision.and_then(|decision| decision.outcome.reason())
            }
            _ => None,
        };
        Self {
            state,
            is_barred: check.answer(said.as_ref()) == CreciCheckAnswer::Barred,
            since: asked_at.or(decision.map(|decision| decision.decided_at)),
            reason: reason.cloned(),
            missing,
            events,
        }
    }
}

pub struct GetCreciCheckUseCase {
    creci_check_repository: Arc<dyn CreciCheckRepository>,
}

impl GetCreciCheckUseCase {
    pub fn new(creci_check_repository: Arc<dyn CreciCheckRepository>) -> Self {
        Self {
            creci_check_repository,
        }
    }

    /// `profile` is the one that goes in the same answer.
    pub async fn handle(
        &self,
        actor: &Actor,
        profile: &Profile,
    ) -> Result<CreciCheckView, UseCaseError> {
        let record = self.creci_check_repository.find(actor.user_id()).await?;
        Ok(CreciCheckView::new(profile, record))
    }
}
