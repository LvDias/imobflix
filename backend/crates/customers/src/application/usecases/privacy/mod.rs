pub mod anonymize;
pub mod export;
pub mod merge;

use shared_kernel::{Actor, Channel, UseCaseError};

fn authorize(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require("customer:manage")?;
    if actor.channel() != Channel::Web {
        return Err(UseCaseError::Forbidden);
    }
    Ok(())
}
