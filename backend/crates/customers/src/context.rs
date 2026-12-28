use std::sync::Arc;

use shared_kernel::{Encryption, Storage};
use sqlx::PgPool;
use time::Duration;

use crate::application::ports::{
    Limits, MemberDirectory, PasswordCheck, PropertyDirectory, SiteFormLimits,
};
use crate::infra::database::{AccountManagers, OwnedProperties, PropertyLock};
use crate::infra::jobs::DepartureSwitches;

#[derive(Clone)]
pub struct CustomersContext {
    pub pool: PgPool,
    pub encryption: Encryption,
    pub members: Arc<dyn MemberDirectory>,
    pub managers: Arc<dyn AccountManagers>,
    pub properties: Arc<dyn OwnedProperties>,
    pub limits: Arc<dyn Limits>,
    pub passwords: Arc<dyn PasswordCheck>,
    pub property_directory: Arc<dyn PropertyDirectory>,
    pub property_lock: Arc<dyn PropertyLock>,
    pub deal_stopped_after_days: i64,
    pub storage: Arc<dyn Storage>,
    pub site_form_limits: SiteFormLimits,
    /// The routines and what the pages promise read the same ones.
    pub departures: DepartureSwitches,
    /// Who referred a customer: docs/product/referral-and-reviews.md, R1a.
    pub referrals_enabled: bool,
    /// `VISITS_ENABLED`: off, no new visit is scheduled.
    pub visits_enabled: bool,
    /// `PROPERTY_VISITS_ENABLED`: docs/product/visits.md, 23 to 32.
    pub property_visits_enabled: bool,
    /// `PROPERTY_MATCH_ENABLED`: docs/product/property-match.md.
    pub property_match_enabled: bool,
    /// `PROPOSALS_ENABLED`: off, a proposal with a state is shown as the line it is, and none is registered or answered.
    pub proposals_enabled: bool,
    /// `RENT_FUNNEL_ENABLED`: docs/product/rent-funnel.md. Off, no rental deal enters, and the ones that exist go on.
    pub rent_funnel_enabled: bool,
    /// None: no notice to who brought a customer is erased by time.
    pub owner_notice_retention: Option<Duration>,
}
