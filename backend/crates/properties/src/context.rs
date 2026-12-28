use std::sync::Arc;

use shared_kernel::{Encryption, Storage};
use sqlx::PgPool;

use crate::application::ports::{
    FollowedDeals, MemberDirectory, OwnerDirectory, PhotoSpace, RevealLimit,
};
use crate::infra::database::{MemberLock, OwnerLock, ReservedDeals, WriteDoor};

#[derive(Clone)]
pub struct PropertiesContext {
    pub pool: PgPool,
    pub members: Arc<dyn MemberDirectory>,
    pub storage: Arc<dyn Storage>,
    pub photo_space: PhotoSpace,
    pub owners: Arc<dyn OwnerDirectory>,
    pub followed_deals: Arc<dyn FollowedDeals>,
    pub owner_lock: Arc<dyn OwnerLock>,
    pub member_lock: Arc<dyn MemberLock>,
    pub reserved_deals: Arc<dyn ReservedDeals>,
    pub reveal_limit: Arc<dyn RevealLimit>,
    pub encryption: Encryption,
    pub agency_properties_enabled: bool,
    /// Who referred a property: docs/product/referral-and-reviews.md, R1b.
    pub referrals_enabled: bool,
    /// Whether the search also finds a property by the name of its owner.
    pub owner_search_enabled: bool,
    /// Whether a new fee of a rental goes to a review in the finance.
    pub rental_fees_enabled: bool,
    /// The percentage of each landlord: docs/product/rentals-monthly.md, 20.1.
    pub transfer_shares_enabled: bool,
    /// Nothing arrives from an agency for now.
    pub is_delivery_paused: bool,
}

impl PropertiesContext {
    pub(crate) fn write_door(&self) -> WriteDoor {
        WriteDoor::new(self.pool.clone(), self.member_lock.clone())
    }
}
