pub mod anonymize;
pub mod compare;
pub mod erase_kept_values;
pub mod export;
pub mod list_removed;
pub mod merge;
pub mod preview_anonymization;
pub mod preview_restoration;
pub mod restore;

use shared_kernel::{Actor, Channel, UseCaseError};

fn authorize(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require("customer:manage")?;
    require_web(actor)
}

fn require_web(actor: &Actor) -> Result<(), UseCaseError> {
    if actor.channel() != Channel::Web {
        return Err(UseCaseError::Forbidden);
    }
    Ok(())
}
