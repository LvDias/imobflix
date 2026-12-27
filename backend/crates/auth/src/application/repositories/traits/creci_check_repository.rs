use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::creci_check::{CreciCheck, CreciCheckEvent};

pub const LAST_EVENTS: u8 = 20;

pub struct CreciCheckRecord {
    pub check: CreciCheck,
    /// The last ones, never more than `LAST_EVENTS`, the newest first.
    pub events: Vec<CreciCheckEvent>,
}

/// The versions of the two steps that a request was made from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AskedFrom {
    pub identification: i32,
    pub creci: i32,
}

#[async_trait]
pub trait CreciCheckRepository: Send + Sync {
    async fn find(&self, user_id: Uuid) -> Result<Option<CreciCheckRecord>, UseCaseError>;

    /// With the profile held: a conflict when it, its card or the check are not the ones this was made from.
    async fn ask(
        &self,
        check: &CreciCheck,
        event: &CreciCheckEvent,
        from: AskedFrom,
    ) -> Result<(), UseCaseError>;
}
