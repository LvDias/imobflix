use shared_kernel::Actor;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub operation: &'static str,
    pub id: Uuid,
}

impl Action {
    pub fn new(actor: &Actor, operation: &'static str, id: Uuid) -> Self {
        Self {
            workspace_id: actor.workspace_id(),
            user_id: actor.user_id(),
            operation,
            id,
        }
    }
}
