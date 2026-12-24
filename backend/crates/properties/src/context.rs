use std::sync::Arc;

use sqlx::PgPool;

use crate::application::ports::MemberDirectory;

#[derive(Clone)]
pub struct PropertiesContext {
    pub pool: PgPool,
    pub members: Arc<dyn MemberDirectory>,
}
