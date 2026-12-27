use std::sync::Arc;

use sqlx::PgPool;

use crate::application::ports::{
    BrokerDirectory, CatalogueLimits, OfferAccess, OfferDesk, OfferReader, ReleasedAddress,
};
use crate::application::switches::CatalogueSwitches;

#[derive(Clone)]
pub struct CatalogueContext {
    pub pool: PgPool,
    pub switches: CatalogueSwitches,
    pub ports: CataloguePorts,
}

#[derive(Clone)]
pub struct CataloguePorts {
    pub brokers: Arc<dyn BrokerDirectory>,
    pub offers: Arc<dyn OfferReader>,
    pub addresses: Arc<dyn ReleasedAddress>,
    pub desk: Arc<dyn OfferDesk>,
    pub accesses: Arc<dyn OfferAccess>,
    pub limits: Arc<dyn CatalogueLimits>,
}
