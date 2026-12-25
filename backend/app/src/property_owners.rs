use std::sync::Arc;

use async_trait::async_trait;
use customers::{Limits, NamedContact, OPENINGS_PER_PERSON, REVEALS_PER_PERSON};
use properties::{OwnerContact, OwnerDirectory, OwnerLock, RevealLimit};
use shared_kernel::{Actor, Encryption, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub struct CustomersAsOwners {
    pub pool: PgPool,
    pub encryption: Encryption,
}

impl CustomersAsOwners {
    /// Nothing is stored, and only who has the key goes from it to the customer. Another property, or
    /// another reader, has another one, so that two of them never tell that the person is the same.
    fn reference(&self, actor: &Actor, property_id: Uuid, contact_id: Uuid) -> Option<Uuid> {
        let (account, reader) = (actor.workspace_id(), actor.agency_member_id()?);
        let context = format!("properties.person:{account}:{property_id}:{reader}");
        let hash = self
            .encryption
            .search_hash(&context, &contact_id.to_string());
        let bytes = *hash.first_chunk()?;
        Some(uuid::Builder::from_custom_bytes(bytes).into_uuid())
    }
}

fn owner(contact: NamedContact, reference: Option<Uuid>) -> OwnerContact {
    OwnerContact {
        id: contact.id,
        name: contact.name,
        whatsapp: contact.whatsapp,
        is_removed: contact.is_removed,
        reference,
    }
}

#[async_trait]
impl OwnerDirectory for CustomersAsOwners {
    async fn list(&self, actor: &Actor, ids: &[Uuid]) -> Result<Vec<OwnerContact>, UseCaseError> {
        let contacts = customers::contact_names(&self.pool, actor, ids).await?;
        let seen = contacts.into_iter().map(|contact| owner(contact, None));
        Ok(seen.collect())
    }

    async fn list_of_property(
        &self,
        actor: &Actor,
        property_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<OwnerContact>, UseCaseError> {
        let contacts = customers::contact_names_in_record(&self.pool, actor, ids).await?;
        let of_property = contacts.into_iter().filter_map(|contact| {
            if contact.is_seen {
                return Some(owner(contact, None));
            }
            let reference = self.reference(actor, property_id, contact.id)?;
            Some(owner(contact, Some(reference)))
        });
        Ok(of_property.collect())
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
