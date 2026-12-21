pub mod subscription;
pub mod usage_record;

pub const READ_PERMISSION: &str = "billing:read";
pub const REGISTER_PERMISSION: &str = "billing:register";

#[cfg(test)]
pub(crate) mod test_support {
    use shared_kernel::{Actor, Channel};
    use uuid::Uuid;

    pub fn actor(workspace_id: Uuid, permission: &str) -> Actor {
        Actor::new(
            Uuid::now_v7(),
            workspace_id,
            vec![permission.into()],
            Channel::Web,
        )
    }
}
