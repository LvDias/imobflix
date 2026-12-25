use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, UseCaseError};
use uuid::Uuid;

use super::InMemoryPropertyRepository;
use super::in_memory_property_repository::Row;
use crate::application::repositories::traits::{
    AddressMatch, HistoryEvent, RegistryNumberRepository, RegistryNumberUpdate,
};
use crate::application::scope::SeenBy;
use crate::enterprise::value_objects::{RegistryNumber, Section};

#[async_trait]
impl RegistryNumberRepository for InMemoryPropertyRepository {
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<RegistryNumber>, UseCaseError> {
        let number = |row: &Row| {
            let is_it = row.stored.property.record().id == property_id;
            row.registry_number.clone().filter(|_| is_it)
        };
        Ok(self.read(workspace_id, false, number).pop())
    }

    async fn save(&self, _: &Actor, update: RegistryNumberUpdate) -> Result<(), UseCaseError> {
        let event = HistoryEvent::Updated(vec![Section::RegistryNumber]);
        self.change(
            &update.before,
            update.after,
            event,
            update.member_id,
            |row| {
                row.registry_number = update.registry_number;
            },
        )?;
        self.publish(update.audit);
        Ok(())
    }

    async fn list_matches(
        &self,
        seen: SeenBy,
        registry_number: &RegistryNumber,
        except_id: Option<Uuid>,
    ) -> Result<Vec<AddressMatch>, UseCaseError> {
        let same = |row: &Row| {
            let property = &row.stored.property;
            let number = row.registry_number.as_ref()?;
            let is_same = number.search_key() == registry_number.search_key()
                && Some(property.record().id) != except_id;
            is_same.then(|| AddressMatch {
                id: property.record().id,
                code: property.code(),
                title: property.data().title(),
                district: property.data().district.clone(),
            })
        };
        Ok(self.read_seen(seen, false, same))
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        self.publish(audit);
        Ok(())
    }
}
