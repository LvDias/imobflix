use std::sync::Arc;

use shared_kernel::Storage;
use sqlx::PgPool;

use crate::application::ports::MemberDirectory;

#[derive(Clone)]
pub struct PropertiesContext {
    pub pool: PgPool,
    pub members: Arc<dyn MemberDirectory>,
    pub storage: Arc<dyn Storage>,
}
