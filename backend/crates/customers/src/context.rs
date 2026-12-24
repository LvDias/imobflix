use std::sync::Arc;

use shared_kernel::{Encryption, Storage};
use sqlx::PgPool;

use crate::application::ports::{Limits, MemberDirectory, PasswordCheck, SiteFormLimits};
use crate::infra::database::AccountManagers;
use crate::infra::jobs::DepartureSwitches;

#[derive(Clone)]
pub struct CustomersContext {
    pub pool: PgPool,
    pub encryption: Encryption,
    pub members: Arc<dyn MemberDirectory>,
    pub managers: Arc<dyn AccountManagers>,
    pub limits: Arc<dyn Limits>,
    pub passwords: Arc<dyn PasswordCheck>,
    pub deal_stopped_after_days: i64,
    pub storage: Arc<dyn Storage>,
    pub site_form_limits: SiteFormLimits,
    /// The routines and what the pages promise read the same ones.
    pub departures: DepartureSwitches,
}
