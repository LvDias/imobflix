use std::sync::Arc;

use shared_kernel::{Encryption, Storage};
use sqlx::PgPool;

use crate::application::ports::{MemberDirectory, OwnerDirectory, PhotoSpace, RevealLimit};
use crate::infra::database::OwnerLock;

#[derive(Clone)]
pub struct PropertiesContext {
    pub pool: PgPool,
    pub members: Arc<dyn MemberDirectory>,
    pub storage: Arc<dyn Storage>,
    pub photo_space: PhotoSpace,
    pub owners: Arc<dyn OwnerDirectory>,
    pub owner_lock: Arc<dyn OwnerLock>,
    pub reveal_limit: Arc<dyn RevealLimit>,
    pub encryption: Encryption,
    pub agency_properties_enabled: bool,
}
