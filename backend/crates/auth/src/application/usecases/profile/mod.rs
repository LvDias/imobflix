pub mod get;
pub mod remove_file;
pub mod reveal;
pub mod update_step;
pub mod upload_file;

use std::sync::Arc;
use std::time::Duration;

use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, OutboxEvent, Storage, UseCaseError,
};

use crate::application::repositories::traits::ProfileRepository;
use crate::enterprise::entities::{Profile, StoredFile};
use crate::enterprise::value_objects::ProfileFile;

const PHOTO_URL_LIFETIME: Duration = Duration::from_secs(15 * 60);

pub struct ProfileView {
    pub profile: Profile,
    pub photo_url: Option<String>,
}

async fn find(
    repository: &Arc<dyn ProfileRepository>,
    actor: &Actor,
) -> Result<Profile, UseCaseError> {
    repository
        .find_by_user_id(actor.user_id())
        .await?
        .ok_or(UseCaseError::NotFound("profile"))
}

async fn view(
    repository: &Arc<dyn ProfileRepository>,
    storage: &Arc<dyn Storage>,
    actor: &Actor,
) -> Result<ProfileView, UseCaseError> {
    let profile = find(repository, actor).await?;
    let photo_url = match profile.file(ProfileFile::Photo) {
        Some(photo) => Some(signed_url(storage, photo, PHOTO_URL_LIFETIME).await?),
        None => None,
    };
    Ok(ProfileView { profile, photo_url })
}

async fn signed_url(
    storage: &Arc<dyn Storage>,
    file: &StoredFile,
    lifetime: Duration,
) -> Result<String, UseCaseError> {
    storage
        .presigned_get(file.workspace_id, &file.key, lifetime)
        .await
}

async fn discard(storage: &Arc<dyn Storage>, file: Option<StoredFile>) {
    let Some(file) = file else { return };
    if storage.delete(file.workspace_id, &file.key).await.is_err() {
        tracing::warn!(workspace_id = %file.workspace_id, key = %file.key, "unused profile file was not deleted");
    }
}

fn audit(
    actor: &Actor,
    action: AuditAction,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    AuditEntry::new(actor, action, "profile", actor.user_id(), changes)
        .into_event(actor.workspace_id())
}

#[cfg(test)]
mod test_support;
