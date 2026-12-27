pub mod download;
mod file;
pub mod get;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::OwnDataRepository;
use crate::enterprise::entities::DATA_COPY_WAIT;

pub(super) use download::on_hold;
pub(super) use file::archive;

pub(super) async fn held_until(
    repository: &dyn OwnDataRepository,
    user_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<OffsetDateTime>, UseCaseError> {
    let changed_at = repository.last_change_that_holds(user_id).await?;
    Ok(changed_at
        .map(|changed_at| changed_at + DATA_COPY_WAIT)
        .filter(|available_at| *available_at > now))
}
