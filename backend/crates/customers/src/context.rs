use std::sync::Arc;

use shared_kernel::{Encryption, Storage};
use sqlx::PgPool;

use crate::application::ports::{Limits, MemberDirectory, SiteFormLimits};

#[derive(Clone)]
pub struct CustomersContext {
    pub pool: PgPool,
    pub encryption: Encryption,
    pub members: Arc<dyn MemberDirectory>,
    pub limits: Arc<dyn Limits>,
    pub deal_stopped_after_days: i64,
    pub storage: Arc<dyn Storage>,
    pub site_form_limits: SiteFormLimits,
}
