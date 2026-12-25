use std::sync::Arc;

use async_trait::async_trait;
use auth::AuthContext;
use customers::CustomersContext;
use properties::{Member, MemberDirectory, PhotoSpace, PropertiesContext};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::property_owners::{CustomersAsOwners, RevealsOfCustomers};

pub struct AuthPropertyMembers(pub AuthContext);

pub fn properties_context(
    pool: PgPool,
    auth: &AuthContext,
    customers: &CustomersContext,
    photo_space: PhotoSpace,
) -> PropertiesContext {
    let owners = Arc::new(CustomersAsOwners {
        pool: pool.clone(),
        encryption: customers.encryption.clone(),
    });
    PropertiesContext {
        pool,
        members: Arc::new(AuthPropertyMembers(auth.clone())),
        owners: owners.clone(),
        owner_lock: owners,
        reveal_limit: Arc::new(RevealsOfCustomers(customers.limits.clone())),
        encryption: customers.encryption.clone(),
        storage: customers.storage.clone(),
        photo_space,
        agency_properties_enabled: auth.agency_properties_enabled(),
    }
}

#[async_trait]
impl MemberDirectory for AuthPropertyMembers {
    async fn list_active(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError> {
        let members = self.0.members_with(workspace_id, "member:read").await?;
        let members = members.into_iter().map(|member| Member {
            id: member.id,
            user_id: member.user_id,
            name: member.name,
        });
        Ok(members.collect())
    }
}
