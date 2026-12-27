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
    pub is_own: bool,
}

pub struct CheckPage {
    pub checks: Vec<PersonCheck>,
    pub waiting: u64,
    pub due: u64,
}

/// What somebody of the team read, for the record of who looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseView {
    Case,
    Photo,
    Search,
}

/// What a decision is made with. For one, it is read with the profile and the check locked.
pub struct CaseFacts {
    pub check: CreciCheck,
    pub state: CreciCheckState,
    /// Of who asks, also through another login: the document is the one of their profile or individual account.
    pub is_own: bool,
    /// Somebody else is checked, or was ever suspended, with the same number in the same state.
    pub same_number: bool,
    pub was_ever_approved: bool,
    /// In this login.
    pub was_refused_or_suspended: bool,
    /// Another login with the same document, which may be of somebody else. Not for a photo that could not be read.
    pub same_document_refused: bool,
    /// When who asks opened the card of this person, the last time that the photo reached them.
    pub card_shown_at: Option<OffsetDateTime>,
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
        team: &SignedInUser,
    ) -> Result<CheckPage, UseCaseError>;

    /// `number` as `comparable_number` gives it. Only who was already decided, up to 20, the last decision first.
    /// This one, `find` and `photo` leave the record of who looked before they answer.
    async fn search(
        &self,
        state: &str,
        number: &str,
        team: &SignedInUser,
    ) -> Result<Vec<PersonCheck>, UseCaseError>;

    async fn find(&self, user_id: Uuid, team: &SignedInUser) -> Result<CaseFile, UseCaseError>;

    async fn photo(&self, user_id: Uuid, team: &SignedInUser) -> Result<StoredFile, UseCaseError>;

    /// The look is recorded when this answers, whatever happens to the photo later. It proves nothing by itself.
    async fn record_card_opened(
        &self,
        user_id: Uuid,
        team: &SignedInUser,
        choose: ChooseCard<'_>,
    ) -> Result<(StoredFile, CreciCheckEvent), UseCaseError>;

    /// The photo of this look is ready to go: the proof that an approval asks for.
    async fn record_card_shown(&self, opened: &CreciCheckEvent) -> Result<(), UseCaseError>;

    /// The row, its event and the e-mail to the person, all or none.
    async fn decide(
        &self,
        user_id: Uuid,
        team: &SignedInUser,
        decide: Decide<'_>,
    ) -> Result<(), UseCaseError>;
}
