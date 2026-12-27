use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EntryDesk, EntryDetails, changed_at_its_origin, ensure_version};
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::Entry;
use crate::enterprise::value_objects::EntryStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovalScope {
    One,
    Following,
}

pub struct RemoveEntryRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub scope: RemovalScope,
}

pub struct RemoveEntryResponse {
    pub data: Vec<EntryDetails>,
}

pub struct RemoveEntryUseCase {
    desk: EntryDesk,
}

impl RemoveEntryUseCase {
    pub fn new(desk: EntryDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveEntryRequest,
    ) -> Result<RemoveEntryResponse, UseCaseError> {
        actor.require_change()?;
        let entry = self
            .desk
            .find_to_change(actor, request.book_id, request.id)
            .await?;
        ensure_version(&entry, request.version)?;
        let removed = match request.scope {
            RemovalScope::One if entry.is_linked() => return Err(changed_at_its_origin(&entry)),
            RemovalScope::One => vec![entry],
            RemovalScope::Following => self.pending_from(entry).await?,
        };
        let batch = removed
            .iter()
            .cloned()
            .fold(EntryBatch::new(actor), EntryBatch::remove);
        self.desk.entry_repository.save(&batch).await?;
        Ok(RemoveEntryResponse {
            data: self.desk.details(actor, request.book_id, removed).await?,
        })
    }

    async fn pending_from(&self, entry: Entry) -> Result<Vec<Entry>, UseCaseError> {
        let first = entry.installment().ok_or_else(|| {
            UseCaseError::validation("scope", "Este lançamento não faz parte de um parcelamento.")
        })?;
        let mut parts = self
            .desk
            .entry_list_repository
            .installments_from(entry.workspace_id(), entry.book_id(), first)
            .await?;
        parts.retain(|part| part.data().status == EntryStatus::Pending && !part.is_linked());
        if parts.is_empty() {
            return Err(UseCaseError::Refused(
                "Nenhuma destas parcelas está aguardando.".into(),
            ));
        }
        Ok(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::EntryRepository;
    use crate::application::usecases::entry::scene::{Scene, field, status};
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::EntryGroup;
    use crate::test_support::owner;

    async fn remove(
        scene: &Scene,
        actor: &Actor,
        entry: &Entry,
        scope: RemovalScope,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let request = RemoveEntryRequest {
            book_id: entry.book_id(),
            id: entry.id(),
            version: scene.stored(entry.id()).map_or(1, |entry| entry.version()),
            scope,
        };
        let response = RemoveEntryUseCase::new(scene.desk.clone())
            .handle(actor, request)
            .await?;
        Ok(response
            .data
            .iter()
            .map(|details| details.entry.id())
            .collect())
    }

    async fn split(scene: &Scene, count: u16) -> Vec<Entry> {
        let data = scene.company.entry(EntryGroup::Income);
        let created = scene.register(data, Some(count)).await.unwrap();
        created.into_iter().map(|details| details.entry).collect()
    }

    async fn change(scene: &Scene, entry: &Entry, data: EntryData) {
        let after = entry.changed(&scene.company.book, 1, data).unwrap();
        let batch = EntryBatch::new(&scene.owner).update(entry.clone(), after);
        scene.entries.save(&batch).await.unwrap();
    }

    #[tokio::test]
    async fn this_and_the_next_ones_leaves_the_earlier_the_settled_and_the_linked() {
        let scene = Scene::new();
        let other_series = split(&scene, 2).await;
        let parts = split(&scene, 6).await;
        let settled = EntryData {
            status: EntryStatus::Settled,
            ..parts[2].data().clone()
        };
        change(&scene, &parts[2], settled).await;
        let transferred = EntryData {
            transfer_id: Some(Uuid::now_v7()),
            ..parts[3].data().clone()
        };
        change(&scene, &parts[3], transferred).await;
        let cancelled = EntryData {
            status: EntryStatus::Cancelled,
            ..parts[4].data().clone()
        };
        change(&scene, &parts[4], cancelled).await;

        let following = RemovalScope::Following;
        let removed = remove(&scene, &scene.owner, &parts[1], following).await;
        assert_eq!(removed.unwrap(), [parts[1].id(), parts[5].id()]);
        let left: Vec<Uuid> = scene.entries.entries().iter().map(Entry::id).collect();
        let expected = [
            &other_series[0],
            &other_series[1],
            &parts[0],
            &parts[2],
            &parts[3],
            &parts[4],
        ];
        assert_eq!(left, expected.map(Entry::id));

        let nothing = remove(&scene, &scene.owner, &parts[2], following).await;
        assert!(matches!(nothing, Err(UseCaseError::Refused(_))));
    }

    #[tokio::test]
    async fn only_this_one_removes_it_in_any_status_and_records_it() {
        let scene = Scene::new();
        let parts = split(&scene, 2).await;
        let removed = remove(&scene, &scene.owner, &parts[0], RemovalScope::One).await;
        assert_eq!(removed.unwrap(), [parts[0].id()]);
        assert_eq!(scene.entries.entries(), [parts[1].clone()]);
        assert_eq!(scene.entries.events().len(), 3);
        let again = remove(&scene, &scene.owner, &parts[0], RemovalScope::One).await;
        assert_eq!(status(again), 404);
    }

    #[tokio::test]
    async fn what_changed_since_the_person_saw_it_is_not_removed() {
        let scene = Scene::new();
        let parts = split(&scene, 2).await;
        let data = EntryData {
            note: Some("Nota".into()),
            ..parts[0].data().clone()
        };
        change(&scene, &parts[0], data).await;
        for scope in [RemovalScope::One, RemovalScope::Following] {
            let request = RemoveEntryRequest {
                book_id: scene.book_id(),
                id: parts[0].id(),
                version: 1,
                scope,
            };
            let use_case = RemoveEntryUseCase::new(scene.desk.clone());
            let refused = use_case.handle(&scene.owner, request).await;
            assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        }
        assert_eq!(scene.entries.entries().len(), 2);
    }

    #[tokio::test]
    async fn an_entry_of_another_action_is_removed_only_there() {
        let scene = Scene::new();
        for entry in scene.linked().await {
            let refused = remove(&scene, &scene.owner, &entry, RemovalScope::One).await;
            assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        }
        let sent = scene.transfer().await;
        let refused = remove(&scene, &scene.company_member, &sent, RemovalScope::One).await;
        assert_eq!(status(refused), 403);
    }

    #[tokio::test]
    async fn a_plain_entry_has_no_next_ones_and_strangers_find_nothing() {
        let scene = Scene::new();
        let data = scene.company.entry(EntryGroup::Income);
        let entry = scene.store(&scene.company, data).await;
        let refused = remove(&scene, &scene.owner, &entry, RemovalScope::Following).await;
        assert_eq!(field(refused).as_deref(), Some("scope"));
        let stranger = owner(Uuid::now_v7());
        let refused = remove(&scene, &stranger, &entry, RemovalScope::One).await;
        assert_eq!(status(refused), 404);
        assert_eq!(scene.entries.entries().len(), 1);
    }
}
