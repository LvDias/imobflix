mod usage_consumer;
mod workspace_created_consumer;

pub use usage_consumer::UsageConsumer;
pub use workspace_created_consumer::{WORKSPACE_CREATED, WorkspaceCreatedConsumer};

use shared_kernel::{Actor, Channel};
use uuid::Uuid;

use crate::application::usecases::REGISTER_PERMISSION;

fn system_actor(workspace_id: Uuid) -> Actor {
    Actor::new(
        Uuid::nil(),
        workspace_id,
        vec![REGISTER_PERMISSION.to_string()],
        Channel::System,
    )
}
