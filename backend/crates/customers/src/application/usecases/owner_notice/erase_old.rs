use std::sync::Arc;

use shared_kernel::UseCaseError;
use time::{Duration, OffsetDateTime};

use crate::application::repositories::traits::OwnerNoticeRepository;

/// The old name, WhatsApp and e-mail go by the day of the change, seen or not. A notice goes by the day it was seen,
/// and one that nobody saw stays without them.
pub struct EraseOldNoticesUseCase {
    pub notices: Arc<dyn OwnerNoticeRepository>,
    /// None: nothing is erased by time.
    pub kept_for: Option<Duration>,
}

impl EraseOldNoticesUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let Some(kept_for) = self.kept_for else {
            return Ok(());
        };
        let limit = now - kept_for;
        let (mut values, mut notices) = (0, 0);
        loop {
            match self.notices.erase_previous_before(limit).await? {
                0 => break,
                erased => values += erased,
            }
        }
        loop {
            match self.notices.delete_seen_before(limit).await? {
                0 => break,
                deleted => notices += deleted,
            }
        }
        if values + notices > 0 {
            tracing::info!(values, notices, "old notices were erased");
        }
        Ok(())
    }
}
