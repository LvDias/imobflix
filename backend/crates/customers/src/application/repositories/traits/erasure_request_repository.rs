use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{Erased, ItemsToErase, ShownToErase};
use crate::application::ports::{AccountPeople, ErasureEmail, OwnerNoticeEmail};
use crate::application::scope::Scope;
use crate::enterprise::entities::{ErasureStatus, ErasureTarget, ErasureTerms};
use crate::enterprise::value_objects::DocumentKind;

/// The written request of the person concerned, already in the bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasureAttachment {
    pub storage_key: String,
    pub sha256: [u8; 32],
}

pub struct NewErasureRequest<'a> {
    pub author_id: Uuid,
    pub contact_id: Uuid,
    pub target: ErasureTarget,
    pub reason: &'a str,
    pub attachment: Option<ErasureAttachment>,
    /// Only counts for the whole customer.
    pub shown: &'a ShownToErase,
    pub people: &'a AccountPeople,
}

/// The day the 5 years are counted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeptFrom {
    pub closed_on: Date,
    /// The end of a rental, and not of a deal.
    pub of_rental: bool,
}

/// What keeps the data that an open request would erase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptBy {
    Deal,
    RentalInForce,
    EndedRental,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenErasure {
    Opened(Uuid),
    Retained(KeptFrom),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErasureAnswer {
    Contest {
        reason: String,
        /// What the broker read: with the document there, contesting stops nothing.
        saw_document: bool,
    },
    Attach(ErasureAttachment),
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErasureChange {
    pub request_id: Uuid,
    pub contact_id: Uuid,
    pub target: ErasureTarget,
}

pub type ErasureRequestAudit<'a> =
    &'a (dyn Fn(ErasureChange) -> Result<OutboxEvent, UseCaseError> + Send + Sync);

/// Also what was confirmed, as the server found it.
pub type ConfirmedItemsAudit<'a> =
    &'a (dyn Fn(ErasureChange, &ShownToErase) -> Result<OutboxEvent, UseCaseError> + Send + Sync);

/// What the routine did to one request, for the audit and the bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettledErasure {
    pub workspace_id: Uuid,
    pub asked_by: Uuid,
    pub change: ErasureChange,
    pub status: ErasureStatus,
    pub erased: Erased,
}

pub type SettledAudit<'a> =
    &'a (dyn Fn(&SettledErasure) -> Result<OutboxEvent, UseCaseError> + Send + Sync);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DueErasure {
    pub id: Uuid,
    pub workspace_id: Uuid,
}

#[derive(Clone, Copy, Default)]
pub struct ErasureRequestFilter {
    pub status: Option<ErasureStatus>,
    pub contact_id: Option<Uuid>,
    /// The reader can still contest it, or it was contested and waits for their document.
    pub is_answerable: bool,
}

/// A closing recorded after the request, of a deal that nobody reopened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedClosing {
    pub closing_id: Uuid,
    pub deal_id: Uuid,
    pub property_title: Option<String>,
    pub closed_on: Date,
    pub closed_by: Uuid,
    pub recorded_at: OffsetDateTime,
    pub is_confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedErasure {
    pub id: Uuid,
    pub contact_id: Uuid,
    /// None when the reader does not see the customer now, and then both reasons are None too.
    pub contact_name: Option<String>,
    pub is_contact_removed: bool,
    /// The customer left with the broker: nothing here changes any more.
    pub is_only_agency_copy: bool,
    /// Open, and with a property of who left that names the person and has no copy yet.
    pub waits_for_property_copy: bool,
    pub target: ErasureTarget,
    pub status: ErasureStatus,
    pub broker_member_id: Uuid,
    pub requested_by: Uuid,
    pub reason: Option<String>,
    pub created_at: OffsetDateTime,
    pub terms: ErasureTerms,
    pub contested_at: Option<OffsetDateTime>,
    pub contest_reason: Option<String>,
    pub attached_at: Option<OffsetDateTime>,
    pub attached_by: Option<Uuid>,
    pub retained_until: Option<Date>,
    /// None when the reader does not see the customer now.
    pub kept_by: Option<KeptBy>,
    pub question_since: Option<OffsetDateTime>,
    /// What leaves of the properties changed, and waits to be confirmed again.
    pub items_since: Option<OffsetDateTime>,
    /// While it waits for an answer: what another closed deal does even if the answer is no.
    pub kept_anyway_until: Option<Date>,
    pub refused_at: Option<OffsetDateTime>,
    pub refused_by: Option<Uuid>,
    pub closings: Vec<ListedClosing>,
    pub closed_at: Option<OffsetDateTime>,
    pub closed_by: Option<Uuid>,
    pub document_kind: Option<DocumentKind>,
}

#[async_trait]
pub trait ErasureRequestRepository: Send + Sync {
    async fn open(
        &self,
        scope: Scope,
        request: NewErasureRequest<'_>,
        now: OffsetDateTime,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<OpenErasure, UseCaseError>;

    /// Refuses as opening one with a file would, before the file is stored. Some: a deal closed on
    /// that day keeps the data.
    async fn check_opening(
        &self,
        scope: Scope,
        contact_id: Uuid,
        target: ErasureTarget,
        shown: &ShownToErase,
        now: OffsetDateTime,
    ) -> Result<Option<KeptFrom>, UseCaseError>;

    /// Also of a customer who is held, was removed or left with the broker.
    async fn items_to_erase(
        &self,
        scope: Scope,
        contact_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ItemsToErase, UseCaseError>;

    /// What was seen for the request about the whole customer, open or waiting for the copy of who left, in
    /// place of what was seen before.
    async fn confirm_items(
        &self,
        scope: Scope,
        contact_id: Uuid,
        shown: &ShownToErase,
        now: OffsetDateTime,
        audit: ConfirmedItemsAudit<'_>,
    ) -> Result<(), UseCaseError>;

    /// Answers as attaching now would, before the file is stored.
    async fn check_attachment(
        &self,
        scope: Scope,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ErasureTerms, UseCaseError>;

    async fn answer(
        &self,
        scope: Scope,
        id: Uuid,
        answer: ErasureAnswer,
        now: OffsetDateTime,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<(), UseCaseError>;

    async fn list(
        &self,
        scope: Scope,
        filter: ErasureRequestFilter,
        page: PageRequest,
        now: OffsetDateTime,
    ) -> Result<(Vec<ListedErasure>, u64), UseCaseError>;

    /// The key of the written request, once its opening is in the audit.
    async fn open_attachment(
        &self,
        scope: Scope,
        id: Uuid,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<String, UseCaseError>;

    /// The next e-mail of its own to send now, held for a while against another process.
    async fn claim_email(&self, now: OffsetDateTime) -> Result<Option<ErasureEmail>, UseCaseError>;

    async fn email_sent(
        &self,
        email: &OwnerNoticeEmail,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn list_due(&self, now: OffsetDateTime) -> Result<Vec<DueErasure>, UseCaseError>;

    /// None when there was nothing to do: another process did it, or it is not time any more.
    async fn settle(
        &self,
        id: Uuid,
        people: &AccountPeople,
        now: OffsetDateTime,
        audit: SettledAudit<'_>,
    ) -> Result<Option<SettledErasure>, UseCaseError>;
}

/// "Yes, the deals keep the data", or "no". `seen`: the closings that the page showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingAnswer {
    pub keeps: bool,
    pub seen: Vec<Uuid>,
}

#[async_trait]
pub trait ClosingAnswerRepository: Send + Sync {
    async fn answer(
        &self,
        scope: Scope,
        id: Uuid,
        answer: ClosingAnswer,
        people: &AccountPeople,
        now: OffsetDateTime,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<(), UseCaseError>;
}
