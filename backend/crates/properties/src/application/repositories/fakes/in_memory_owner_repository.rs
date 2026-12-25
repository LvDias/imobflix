use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use uuid::Uuid;

use super::InMemoryPropertyRepository;
use super::in_memory_property_repository::paged;
use crate::application::repositories::traits::{
    HistoryEvent, OwnerRepository, OwnersUpdate, StoredProperty,
};
use crate::application::scope::SeenBy;
use crate::enterprise::value_objects::Section;

#[async_trait]
impl OwnerRepository for InMemoryPropertyRepository {
    async fn list_ids(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let owners = |row: &super::in_memory_property_repository::Row| {
            (row.stored.property.record().id == property_id).then(|| row.owners.clone())
        };
        let found = self.read(workspace_id, false, owners);
        Ok(found.into_iter().flatten().collect())
    }

    async fn save(&self, update: OwnersUpdate<'_>) -> Result<(), UseCaseError> {
        let event = HistoryEvent::Updated(vec![Section::Owners]);
        self.change(
            &update.before,
            update.after,
            event,
            update.member_id,
            |row| {
                row.owners.retain(|id| !update.change.removed.contains(id));
                row.owners.extend(&update.change.added);
            },
        )?;
        self.publish(update.audit);
        Ok(())
    }

    async fn list_properties(
        &self,
        seen: SeenBy,
        contact_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<StoredProperty>, u64), UseCaseError> {
        let owned = |row: &super::in_memory_property_repository::Row| {
            row.owners.contains(&contact_id).then(|| row.stored.clone())
        };
        Ok(paged(self.read_seen(seen, false, owned), page))
    }
}
