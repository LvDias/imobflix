use std::sync::Arc;

use sqlx::PgPool;

use crate::application::members::DashboardMembers;

#[derive(Clone)]
pub struct DashboardsContext {
    pub pool: PgPool,
    pub members: Arc<dyn DashboardMembers>,
}
