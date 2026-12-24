pub mod download;
mod file;
pub mod get;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::OwnDataRepository;
use crate::enterprise::entities::DATA_COPY_WAIT;

async fn held_until(
    repository: &dyn OwnDataRepository,
    user_id: Uuid,
    has_two_factor: bool,
    now: OffsetDateTime,
) -> Result<Option<OffsetDateTime>, UseCaseError> {
    if has_two_factor {
        return Ok(None);
    }
    let changed_at = repository.last_sensitive_change(user_id).await?;
    Ok(changed_at
        .map(|changed_at| changed_at + DATA_COPY_WAIT)
        .filter(|available_at| *available_at > now))
}
