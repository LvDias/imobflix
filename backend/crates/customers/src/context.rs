use std::sync::Arc;

use shared_kernel::Encryption;
use sqlx::PgPool;

use crate::application::ports::MemberDirectory;

#[derive(Clone)]
pub struct CustomersContext {
    pub pool: PgPool,
    pub encryption: Encryption,
    pub members: Arc<dyn MemberDirectory>,
}
