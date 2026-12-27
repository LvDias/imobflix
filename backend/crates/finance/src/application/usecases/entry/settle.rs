use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{EntryDesk, EntryDetails, changed_at_its_origin, ensure_version};
use crate::enterprise::entities::EntryData;
use crate::enterprise::value_objects::EntryStatus;

pub struct SettleEntryRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub date: Date,
}

pub struct SettleEntryResponse {
    pub data: EntryDetails,
}

pub struct SettleEntryUseCase {
    desk: EntryDesk,
}

impl SettleEntryUseCase {
    pub fn new(desk: EntryDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SettleEntryRequest,
    ) -> Result<SettleEntryResponse, UseCaseError> {
        actor.require_change()?;
        let entry = self
            .desk
            .find_to_change(actor, request.book_id, request.id)
            .await?;
        ensure_version(&entry, request.version)?;
        if entry.is_linked() {
            return Err(changed_at_its_origin(&entry));
        }
        if entry.data().status != EntryStatus::Pending {
            return Err(UseCaseError::Refused(
                "Só um lançamento aguardando pode ser efetivado.".into(),
            ));
        }
        let catalog = self
            .desk
            .entry_repository
            .catalog(actor.workspace_id(), request.book_id)
            .await?;
        let data = EntryData {
            date: request.date,
            status: EntryStatus::Settled,
            ..entry.data().clone()
        };
        let after = entry.changed(&catalog, request.version, data)?;
        Ok(SettleEntryResponse {
            data: self.desk.save_change(actor, entry, after).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::entry::scene::{Scene, field, status};
    use crate::enterprise::entities::Entry;
    use crate::enterprise::value_objects::EntryGroup;

    async fn settle(
        scene: &Scene,
        actor: &Actor,
        entry: &Entry,
        version: i32,
    ) -> Result<EntryDetails, UseCaseError> {
        let request = SettleEntryRequest {
            book_id: entry.book_id(),
            id: entry.id(),
            version,
            date: date!(2026 - 02 - 03),
        };
        SettleEntryUseCase::new(scene.desk.clone())
            .handle(actor, request)
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn a_pending_entry_is_settled_on_the_date_given_and_only_once() {
        let scene = Scene::new();
        let data = scene.company.entry(EntryGroup::Income);
        let entry = scene.store(&scene.company, data.clone()).await;
        let saved = settle(&scene, &scene.owner, &entry, 1).await.unwrap();
        let expected = EntryData {
            date: date!(2026 - 02 - 03),
            status: EntryStatus::Settled,
            ..data
        };
        assert!(*saved.entry.data() == expected);
        let stale = settle(&scene, &scene.owner, &entry, 1).await;
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));
        let again = settle(&scene, &scene.owner, &entry, 2).await;
        assert!(matches!(again, Err(UseCaseError::Refused(_))));
    }

    #[tokio::test]
    async fn only_the_invoice_settles_a_card_entry_and_only_the_origin_a_linked_one() {
        let scene = Scene::new();
        let card = scene
            .store(&scene.company, scene.company.card_entry())
            .await;
        let refused = settle(&scene, &scene.owner, &card, 1).await;
        assert_eq!(field(refused).as_deref(), Some("status"));
        for entry in scene.linked().await {
            let refused = settle(&scene, &scene.owner, &entry, 1).await;
            assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        }
        let sent = scene.transfer().await;
        let refused = settle(&scene, &scene.company_member, &sent, 1).await;
        assert_eq!(status(refused), 403);
    }
}
