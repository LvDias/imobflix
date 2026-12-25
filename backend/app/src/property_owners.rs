use std::sync::Arc;

use async_trait::async_trait;
use customers::{Limits, OPENINGS_PER_PERSON, REVEALS_PER_PERSON};
use properties::{OwnerContact, OwnerDirectory, OwnerLock, RevealLimit};
use shared_kernel::{Actor, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub struct CustomersAsOwners {
    pub pool: PgPool,
}

#[async_trait]
impl OwnerDirectory for CustomersAsOwners {
    async fn list(&self, actor: &Actor, ids: &[Uuid]) -> Result<Vec<OwnerContact>, UseCaseError> {
        let contacts = customers::contact_names(&self.pool, actor, ids).await?;
        let owners = contacts.into_iter().map(|contact| OwnerContact {
            id: contact.id,
            name: contact.name,
            whatsapp: contact.whatsapp,
            is_removed: contact.is_removed,
        });
        Ok(owners.collect())
    }
}

#[async_trait]
impl OwnerLock for CustomersAsOwners {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<(), UseCaseError> {
        customers::hold_contacts(conn, actor, ids).await
    }

    async fn hold_for_rental(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<(), UseCaseError> {
        customers::hold_for_rental(conn, actor, ids).await
    }
}

pub struct RevealsOfCustomers(pub Arc<dyn Limits>);

#[async_trait]
impl RevealLimit for RevealsOfCustomers {
    async fn reserve(&self, actor: &Actor) -> Result<(), UseCaseError> {
        let person = actor.user_id().to_string();
        self.0.reserve(&[(REVEALS_PER_PERSON, &person)]).await
    }

    async fn reserve_opening(&self, actor: &Actor) -> Result<(), UseCaseError> {
        let person = actor.user_id().to_string();
        self.0.reserve(&[(OPENINGS_PER_PERSON, &person)]).await
    }
}
