use shared_kernel::Actor;
use uuid::Uuid;

/// One attempt to register something, made by the client once per form and repeated until an answer arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attempt {
    pub action_id: Uuid,
    pub user_id: Uuid,
}

impl Attempt {
    pub fn new(actor: &Actor, action_id: Uuid) -> Self {
        Self {
            action_id,
            user_id: actor.user_id(),
        }
    }
}
