use std::sync::Arc;

use async_trait::async_trait;
use customers::{
    HeldContact, Limits, NamedContact, OPENINGS_PER_PERSON, PREVIEWS_PER_PERSON, REVEALS_PER_PERSON,
};
use properties::{
    Entering, HeldCustomer, NamedCustomer, OwnerContact, OwnerDirectory, OwnerLock, RevealLimit,
    UnseenPerson,
};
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
        is_company: contact.is_company,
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

    async fn named(&self, actor: &Actor, text: &str) -> Result<Vec<Uuid>, UseCaseError> {
        customers::contacts_named(&self.pool, actor, text).await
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

    async fn list_unseen(
        &self,
        actor: &Actor,
        property_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<UnseenPerson>, UseCaseError> {
        let shown = customers::contact_names_in_record(&self.pool, actor, ids).await?;
        let unseen = ids.iter().filter_map(|id| {
            let contact = shown.iter().find(|contact| contact.id == *id);
            if contact.is_some_and(|contact| contact.is_seen) {
                return None;
            }
            Some(UnseenPerson {
                id: *id,
                reference: self.reference(actor, property_id, *id)?,
                is_shown: contact.is_some(),
            })
        });
        Ok(unseen.collect())
    }
}

fn held(contacts: Vec<HeldContact>) -> Vec<HeldCustomer> {
    let held = contacts.into_iter().map(|contact| HeldCustomer {
        id: contact.id,
        brought_by: contact.owner_member_id,
        is_asked_to_be_erased: contact.is_asked_to_be_erased,
        is_retained: contact.is_retained,
    });
    held.collect()
}

#[async_trait]
impl OwnerLock for CustomersAsOwners {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        entering: &Entering,
    ) -> Result<Vec<HeldCustomer>, UseCaseError> {
        let (seen, referred) = (&entering.seen, &entering.referred);
        let contacts = customers::hold_contacts(conn, actor, seen, referred).await?;
        Ok(held(contacts))
    }

    async fn hold_for_rental(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        entering: &Entering,
    ) -> Result<Vec<HeldCustomer>, UseCaseError> {
        let (seen, referred) = (&entering.seen, &entering.referred);
        let contacts = customers::hold_for_rental(conn, actor, seen, referred).await?;
        Ok(held(contacts))
    }

    async fn read_named(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        ids: &[Uuid],
        is_held: bool,
    ) -> Result<Vec<NamedCustomer>, UseCaseError> {
        let named = customers::read_named_in_record(conn, workspace_id, ids, is_held).await?;
        let named = named.into_iter().map(|contact| NamedCustomer {
            id: contact.id,
            brought_by: contact.owner_member_id,
            is_held: contact.is_asked_to_be_erased || contact.is_retained,
        });
        Ok(named.collect())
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

    async fn reserve_preview(&self, actor: &Actor) -> Result<(), UseCaseError> {
        let person = actor.user_id().to_string();
        self.0.reserve(&[(PREVIEWS_PER_PERSON, &person)]).await
    }
}
