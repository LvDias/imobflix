use async_trait::async_trait;
use shared_kernel::{PageRequest, SignedInUser, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::entities::StoredFile;
use crate::enterprise::entities::creci_check::{CreciCheck, CreciCheckEvent, CreciCheckState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckList {
    /// The requests whose data and card did not change, the oldest first.
    Waiting,
    /// Who is checked and has to be looked at again until today, the oldest day first.
    Due,
}

/// A check beside how it is against the profile of now.
pub struct PersonCheck {
    pub check: CreciCheck,
    pub state: CreciCheckState,
}

pub struct CheckPage {
    pub checks: Vec<PersonCheck>,
    pub waiting: u64,
    pub due: u64,
}

/// What a decision is made with. For one, it is read with the profile and the check locked.
pub struct CaseFacts {
    pub check: CreciCheck,
    pub state: CreciCheckState,
    /// Somebody else is checked with the same number in the same state.
    pub same_number: bool,
    pub was_ever_approved: bool,
    pub was_refused_or_suspended: bool,
    /// The last time that who asks opened the card of this person.
    pub card_opened_at: Option<OffsetDateTime>,
}

pub struct CaseFile {
    pub facts: CaseFacts,
    pub has_photo: bool,
    pub history: Vec<CaseEvent>,
}

pub struct CaseEvent {
    pub event: CreciCheckEvent,
    /// None for the person themselves, and for a login of the team that was closed.
    pub team_user_name: Option<String>,
}

/// The row to be stored, or None when there is nothing to change.
pub type Decide<'a> =
    &'a (dyn Fn(CaseFacts) -> Result<Option<CreciCheck>, UseCaseError> + Send + Sync);

/// The photo that may be opened.
pub type ChooseCard<'a> = &'a (dyn Fn(CaseFacts) -> Result<StoredFile, UseCaseError> + Send + Sync);

/// Who never asked, and who asked to close their login, is in none of these: `NotFound`.
#[async_trait]
pub trait PlatformCaseRepository: Send + Sync {
    async fn list(
        &self,
        list: CheckList,
        today: Date,
        page: PageRequest,
    ) -> Result<CheckPage, UseCaseError>;

    /// `number` as `comparable_number` gives it. Only who was already decided, up to 20, the last decision first.
    async fn search(&self, state: &str, number: &str) -> Result<Vec<PersonCheck>, UseCaseError>;

    async fn find(&self, user_id: Uuid, team_user_id: Uuid) -> Result<CaseFile, UseCaseError>;

    async fn photo(&self, user_id: Uuid) -> Result<StoredFile, UseCaseError>;

    /// The look is recorded when this answers, whatever happens to the photo later.
    async fn record_card_opened(
        &self,
        user_id: Uuid,
        team: &SignedInUser,
        choose: ChooseCard<'_>,
    ) -> Result<StoredFile, UseCaseError>;

    /// The row, its event and the e-mail to the person, all or none.
    async fn decide(
        &self,
        user_id: Uuid,
        team: &SignedInUser,
        decide: Decide<'_>,
    ) -> Result<(), UseCaseError>;
}
