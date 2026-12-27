use std::sync::Arc;

use shared_kernel::{Encryption, Storage};
use sqlx::PgPool;

use crate::application::door::SiteSwitches;
use crate::application::ports::{
    BrokerDirectory, ListingDesk, PortraitPreparer, SiteForm, SiteListings,
};

#[derive(Clone)]
pub struct SitesContext {
    pub pool: PgPool,
    /// Small, with a time limit for each query, and only of the public routes: many visitors never stop the panel.
    pub public_pool: PgPool,
    pub encryption: Encryption,
    pub storage: Arc<dyn Storage>,
    pub switches: SiteSwitches,
    pub of_panel: SitePorts,
    /// The same ones, reading through `public_pool`.
    pub of_public: SitePorts,
    pub desk: Arc<dyn ListingDesk>,
    pub portraits: Arc<dyn PortraitPreparer>,
}

#[derive(Clone)]
pub struct SitePorts {
    pub brokers: Arc<dyn BrokerDirectory>,
    pub listings: Arc<dyn SiteListings>,
    pub forms: Arc<dyn SiteForm>,
}
