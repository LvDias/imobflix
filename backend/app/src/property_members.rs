use std::sync::Arc;

use async_trait::async_trait;
use auth::AuthContext;
use customers::CustomersContext;
use properties::{Member, MemberDirectory, MemberLock, PhotoSpace, PropertiesContext};
use shared_kernel::{Actor, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::followed_deals::DealsOfCustomers;
use crate::property_owners::{CustomersAsOwners, RevealsOfCustomers};
use crate::reserved_deals::DealsOfUnits;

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
        followed_deals: Arc::new(DealsOfCustomers(pool.clone())),
        pool,
        members: Arc::new(AuthPropertyMembers(auth.clone())),
        owners: owners.clone(),
        owner_lock: owners,
        reserved_deals: Arc::new(DealsOfUnits),
        member_lock: Arc::new(MembersOfAgency),
        reveal_limit: Arc::new(RevealsOfCustomers(customers.limits.clone())),
        encryption: customers.encryption.clone(),
        storage: customers.storage.clone(),
        photo_space,
        agency_properties_enabled: auth.agency_properties_enabled(),
        referrals_enabled: customers.referrals_enabled,
        owner_search_enabled: auth.owner_search_enabled(),
        rental_fees_enabled: auth.rental_fees_enabled(),
        transfer_shares_enabled: auth.transfer_shares_enabled(),
        is_delivery_paused: customers.departures.is_delivery_paused(),
    }
}

pub struct MembersOfAgency;

#[async_trait]
impl MemberLock for MembersOfAgency {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        receiver: Option<Uuid>,
    ) -> Result<Option<Actor>, UseCaseError> {
        let Some(member_id) = actor.agency_member_id() else {
            return Ok(None);
        };
        let workspace_id = actor.workspace_id();
        customers::hold_for_write(conn, workspace_id, member_id, receiver.as_slice()).await?;
        let now = auth::current_actor(conn, workspace_id, member_id).await?;
        let now = now.ok_or(UseCaseError::Forbidden)?;
        if !actor.still_holds(&now) {
            return Err(UseCaseError::Refused(
                "O que você pode fazer nesta conta mudou. Copie o que digitou e recarregue a página."
                    .into(),
            ));
        }
        match receiver {
            Some(receiver) => auth::current_actor(conn, workspace_id, receiver).await,
            None => Ok(None),
        }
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

    async fn list_with(
        &self,
        workspace_id: Uuid,
        permission: &str,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let members = self.0.members_with(workspace_id, permission).await?;
        Ok(members.into_iter().map(|member| member.id).collect())
    }
}
