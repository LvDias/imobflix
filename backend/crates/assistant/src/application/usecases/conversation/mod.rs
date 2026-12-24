pub mod erase;
pub mod get;
pub mod list;
#[cfg(test)]
mod tests;

use shared_kernel::{Actor, UseCaseError};

use crate::application::members::{AssistantMembers, member_of};
use crate::application::repositories::traits::Writer;
use crate::context::AssistantConfig;

async fn writer(
    config: Option<&AssistantConfig>,
    members: &dyn AssistantMembers,
    actor: &Actor,
) -> Result<Writer, UseCaseError> {
    actor.require_change()?;
    AssistantConfig::require(config, actor.workspace_id())?;
    Ok(Writer {
        workspace_id: actor.workspace_id(),
        member_id: member_of(members, actor).await?.id,
    })
}
