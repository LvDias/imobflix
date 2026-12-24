use std::sync::Arc;

use shared_kernel::Encryption;
use sqlx::PgPool;

use crate::application::ports::{MemberDirectory, OwnerDirectory, RevealLimit};
use crate::infra::database::OwnerLock;

#[derive(Clone)]
pub struct PropertiesContext {
    pub pool: PgPool,
    pub members: Arc<dyn MemberDirectory>,
    pub owners: Arc<dyn OwnerDirectory>,
    pub owner_lock: Arc<dyn OwnerLock>,
    pub reveal_limit: Arc<dyn RevealLimit>,
    pub encryption: Encryption,
}
