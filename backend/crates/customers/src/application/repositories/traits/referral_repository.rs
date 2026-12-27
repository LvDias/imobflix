use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::ReferralState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Referrer {
    /// None when the record does not open any more. Nothing more is written about them then.
    pub id: Option<Uuid>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Referral {
    pub version: i64,
    pub state: ReferralState,
    pub referrer: Referrer,
    pub note: Option<String>,
    pub invalid_reason: Option<String>,
    pub recorded_at: OffsetDateTime,
    pub recorded_by: Uuid,
    /// When the customer was already registered before the day of the referral.
    pub registered_on: Option<Date>,
    /// In progress for more than 12 months.
    pub is_old: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShownReferral {
    /// The reader does not see the record of who referred, and learns only that there is one.
    Hidden,
    Whole(Box<Referral>),
}

pub struct ReferralToSave {
    pub contact_id: Uuid,
    pub referrer_id: Uuid,
    pub note: Option<String>,
    /// The one that was on the screen. None when there was none.
    pub version: Option<i64>,
    /// Required to change who referred.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferralStep {
    Recorded,
    Changed,
    NoteChanged,
    Removed,
    Invalidated,
    Validated,
}

pub struct ReferralChange {
    pub contact_id: Uuid,
    pub step: ReferralStep,
    pub previous_referrer_id: Option<Uuid>,
    pub referrer_id: Option<Uuid>,
}

pub type ReferralAudit<'a> =
    &'a (dyn Fn(ReferralChange) -> Result<OutboxEvent, UseCaseError> + Send + Sync);

pub struct MadeReferral {
    pub contact_id: Uuid,
    pub name: String,
    pub recorded_at: OffsetDateTime,
    pub state: ReferralState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MadeReferralCounts {
    pub sent: u64,
    pub succeeded: u64,
}

/// A customer that the scope does not see answers 404 in every one of these. A referral whose referrer it does not
/// see is refused in every change, with the same words whoever they are.
#[async_trait]
pub trait ReferralRepository: Send + Sync {
    async fn find(
        &self,
        scope: Scope,
        contact_id: Uuid,
    ) -> Result<Option<ShownReferral>, UseCaseError>;

    async fn save(
        &self,
        scope: Scope,
        author_id: Uuid,
        referral: ReferralToSave,
        audit: ReferralAudit<'_>,
    ) -> Result<(), UseCaseError>;

    async fn remove(
        &self,
        scope: Scope,
        author_id: Uuid,
        contact_id: Uuid,
        version: i64,
        reason: String,
        audit: ReferralAudit<'_>,
    ) -> Result<(), UseCaseError>;

    /// With a reason it stops being valid, and without one it is valid again.
    async fn set_validity(
        &self,
        scope: Scope,
        author_id: Uuid,
        contact_id: Uuid,
        version: i64,
        invalid_reason: Option<String>,
        audit: ReferralAudit<'_>,
    ) -> Result<(), UseCaseError>;

    /// The newest first, and only the customers and the deals that the scope sees.
    async fn list_made(
        &self,
        scope: Scope,
        referrer_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<MadeReferral>, MadeReferralCounts), UseCaseError>;
}
