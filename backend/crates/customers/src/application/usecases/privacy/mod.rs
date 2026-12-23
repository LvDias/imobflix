pub mod anonymize;
pub mod export;
pub mod merge;
pub mod preview_anonymization;

use shared_kernel::{Actor, Channel, UseCaseError};

fn authorize(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require("customer:manage")?;
    if actor.channel() != Channel::Web {
        return Err(UseCaseError::Forbidden);
    }
    Ok(())
}
