use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::DataBlock;

/// What the page tells about a customer who arrived from an agency, never which one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrivalCard {
    pub arrived_at: OffsetDateTime,
    pub told_at: Option<OffsetDateTime>,
    pub reviewed_at: Option<OffsetDateTime>,
    /// The day the agency changed each block. The customer arrived with the value of the broker.
    pub changes: Vec<(DataBlock, Date)>,
    /// The customer of this account who already had the CPF or CNPJ, while they are there.
    pub same_document: Option<(Uuid, String)>,
    /// Another customer of this account has the same WhatsApp or e-mail.
    pub has_same_contact: bool,
    pub missing_files: Vec<String>,
    /// The documents did not wait after this day.
    pub documents_waited_until: Option<Date>,
    pub files_may_name_others: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrivalStep {
    Told,
    Reviewed,
}

impl ArrivalStep {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Told => "arrival_told",
            Self::Reviewed => "arrival_reviewed",
        }
    }
}

#[async_trait]
pub trait ArrivalCardRepository: Send + Sync {
    /// None: this customer did not arrive from an agency.
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<ArrivalCard>, UseCaseError>;

    /// The first time stays. Again, nothing changes and nothing is audited.
    async fn mark(
        &self,
        scope: Scope,
        id: Uuid,
        step: ArrivalStep,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
