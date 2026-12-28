use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::scope::{SeenBy, Writer};
use crate::enterprise::entities::ReferralState;

#[derive(Debug, Clone)]
pub struct StoredReferral {
    pub version: i64,
    /// None when that person was erased.
    pub referrer_id: Option<Uuid>,
    pub note: Option<String>,
    pub is_invalid: bool,
    pub invalid_reason: Option<String>,
    pub recorded_at: OffsetDateTime,
    pub recorded_by_member_id: Uuid,
    /// The day the property was registered, when it was before the one of the referral.
    pub registered_on: Option<Date>,
    pub is_over_12_months: bool,
}

pub enum ReferralChange {
    Save {
        referrer_id: Uuid,
        note: Option<String>,
    },
    Remove,
    /// With the reason of not being valid. None is valid again.
    SetValidity(Option<String>),
}

/// For the history of the property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferralReason {
    pub text: String,
    pub referrer_ids: Vec<Uuid>,
}

pub struct ReferralUpdate<'a> {
    pub writer: &'a Writer<'a>,
    pub member_id: Uuid,
    pub property_id: Uuid,
    /// Of the referral that was read. None when there was none.
    pub version: Option<i64>,
    pub change: ReferralChange,
    /// None too in a removal when who referred was erased.
    pub reason: Option<ReferralReason>,
    pub audit: OutboxEvent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferredProperty {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub recorded_at: OffsetDateTime,
    pub state: ReferralState,
}

pub struct ReferredProperties {
    pub data: Vec<ReferredProperty>,
    pub total: u64,
    /// Of every page.
    pub succeeded: u64,
}

#[async_trait]
pub trait ReferralRepository: Send + Sync {
    /// The caller already found the property.
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<StoredReferral>, UseCaseError>;

    /// Never touches the version of the property.
    async fn save(&self, update: ReferralUpdate<'_>) -> Result<(), UseCaseError>;

    async fn list_properties(
        &self,
        seen: SeenBy,
        referrer_id: Uuid,
        page: PageRequest,
    ) -> Result<ReferredProperties, UseCaseError>;
}
