pub mod download;
mod file;
pub mod get;
pub mod prepare;
pub mod request;

use shared_kernel::{Actor, UseCaseError};
use time::Duration;

use crate::application::repositories::traits::AccountExportRepository;

pub const LIFETIME: Duration = Duration::DAY;

pub fn in_progress() -> UseCaseError {
    UseCaseError::Refused("Já estamos preparando um arquivo de clientes e negócios.".into())
}

pub fn gone() -> UseCaseError {
    UseCaseError::Refused("Este arquivo não existe mais. Peça outro.".into())
}

/// Before anything is said or asked. The transaction of each step reads it again, under lock.
async fn require_holder(
    actor: &Actor,
    repository: &dyn AccountExportRepository,
) -> Result<(), UseCaseError> {
    actor.require_change()?;
    match repository
        .is_holder(actor.workspace_id(), actor.user_id())
        .await?
    {
        true => Ok(()),
        false => Err(UseCaseError::Forbidden),
    }
}
