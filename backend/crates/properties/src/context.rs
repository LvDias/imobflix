use std::sync::Arc;

use sqlx::PgPool;

use crate::application::ports::{MemberDirectory, OwnerDirectory};
use crate::infra::database::OwnerLock;

#[derive(Clone)]
pub struct PropertiesContext {
    pub pool: PgPool,
    pub members: Arc<dyn MemberDirectory>,
    pub owners: Arc<dyn OwnerDirectory>,
    pub owner_lock: Arc<dyn OwnerLock>,
}
