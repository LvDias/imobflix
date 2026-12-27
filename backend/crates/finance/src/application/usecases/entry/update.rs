use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EntryDesk, EntryDetails, EntryFields, changed_at_its_origin, ensure_version};
use crate::enterprise::entities::{BookCatalog, Entry, EntryData};

pub struct UpdateEntryRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub fields: EntryFields,
}

pub struct UpdateEntryResponse {
    pub data: EntryDetails,
}

pub struct UpdateEntryUseCase {
    desk: EntryDesk,
}

impl UpdateEntryUseCase {
    pub fn new(desk: EntryDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateEntryRequest,
    ) -> Result<UpdateEntryResponse, UseCaseError> {
        actor.require_change()?;
        let entry = self
            .desk
            .find_to_change(actor, request.book_id, request.id)
            .await?;
        ensure_version(&entry, request.version)?;
        let catalog = self
            .desk
            .entry_repository
            .catalog(actor.workspace_id(), request.book_id)
            .await?;
        let fields = request.fields;
        let data = EntryData {
            date: fields.date,
            description: fields.description.trim().into(),
            category_id: fields.category_id,
            subcategory_id: fields.subcategory_id,
            payment_method: fields.payment_method,
            account_id: fields.account_id,
            card_id: fields.card_id,
            amount: fields.amount,
            status: fields.status,
            frequency: fields.frequency,
            note: fields.note,
            ..entry.data().clone()
        };
        if entry.is_linked() && !keeps_what_the_origin_controls(&entry, &catalog, &data) {
            return Err(changed_at_its_origin(&entry));
        }
        let after = entry.changed(&catalog, request.version, data)?;
        Ok(UpdateEntryResponse {
            data: self.desk.save_change(actor, entry, after).await?,
        })
    }
}

fn keeps_what_the_origin_controls(entry: &Entry, catalog: &BookCatalog, data: &EntryData) -> bool {
    let free = EntryData {
        category_id: data.category_id,
        subcategory_id: data.subcategory_id,
        note: data.note.clone(),
        ..entry.data().clone()
    };
    let same_group = catalog
        .category(data.category_id)
        .is_none_or(|category| category.data().group == entry.group());
    free == *data && same_group
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::entry::scene::{Scene, field, fields, status};
    use crate::enterprise::entities::{Category, CategoryData};
    use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, EntryStatus, Risk};
    use crate::test_support::{cents, owner};

    async fn update(
        scene: &Scene,
        actor: &Actor,
        entry: &Entry,
        version: i32,
        data: EntryData,
    ) -> Result<EntryDetails, UseCaseError> {
        let request = UpdateEntryRequest {
            book_id: entry.book_id(),
            id: entry.id(),
            version,
            fields: fields(data),
        };
        UpdateEntryUseCase::new(scene.desk.clone())
            .handle(actor, request)
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn the_form_changes_the_entry_and_keeps_where_it_came_from() {
        let scene = Scene::new();
        let data = EntryData {
            external_reference: Some("linha 9".into()),
            origin: EntryOrigin::Commission(Uuid::now_v7()),
            ..scene.company.entry(EntryGroup::Income)
        };
        let entry = scene.store(&scene.company, data.clone()).await;
        let changed = EntryData {
            date: date!(2026 - 03 - 02),
            description: "Outra".into(),
            amount: cents(5),
            status: EntryStatus::Cancelled,
            category_id: scene.company.category(EntryGroup::Redemption),
            account_id: Some(scene.company.account),
            note: Some("Nota".into()),
            ..data
        };
        let saved = update(&scene, &scene.owner, &entry, 1, changed.clone())
            .await
            .unwrap();
        assert!(*saved.entry.data() == changed);
        assert_eq!(saved.entry.group(), EntryGroup::Redemption);
        assert_eq!(saved.entry.version(), 2);
        assert_eq!(scene.entries.events().len(), 2);

        let same = update(&scene, &scene.owner, &entry, 2, changed)
            .await
            .unwrap();
        assert_eq!(same.entry.version(), 2);
        assert_eq!(scene.entries.events().len(), 2);
    }

    #[tokio::test]
    async fn an_old_version_overwrites_nothing() {
        let scene = Scene::new();
        let data = scene.company.entry(EntryGroup::Income);
        let entry = scene.store(&scene.company, data.clone()).await;
        let with = |amount| EntryData {
            amount: cents(amount),
            ..data.clone()
        };
        update(&scene, &scene.owner, &entry, 1, with(10))
            .await
            .unwrap();
        let refused = update(&scene, &scene.owner, &entry, 1, with(20)).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        assert_eq!(scene.stored(entry.id()).unwrap().data().amount.cents(), 10);
    }

    #[tokio::test]
    async fn an_entry_of_another_action_changes_only_category_subcategory_and_note() {
        let mut scene = Scene::new();
        let mut same_group = Vec::new();
        for group in [EntryGroup::Expense, EntryGroup::Withdrawal] {
            let data = CategoryData {
                name: format!("Outra {}", group.as_str()),
                group,
                risk: group.has_risk().then_some(Risk::Low),
                external_reference: None,
            };
            let book = &scene.company.book;
            let category = Category::new(book.workspace_id, book.book_id, data).unwrap();
            same_group.push((group, category.id()));
            scene.company.book.categories.push(category);
        }
        scene.entries.set_catalog(scene.company.book.clone());

        for entry in scene.linked().await {
            let data = entry.data().clone();
            let other_group = scene.company.category(EntryGroup::Investment);
            for refused in [
                EntryData {
                    date: date!(2026 - 02 - 01),
                    ..data.clone()
                },
                EntryData {
                    amount: cents(1),
                    ..data.clone()
                },
                EntryData {
                    status: EntryStatus::Cancelled,
                    ..data.clone()
                },
                EntryData {
                    description: "Outra".into(),
                    ..data.clone()
                },
                EntryData {
                    category_id: other_group,
                    ..data.clone()
                },
            ] {
                let result = update(&scene, &scene.owner, &entry, 1, refused).await;
                assert!(matches!(result, Err(UseCaseError::Refused(_))));
            }
            let (_, category_id) = *same_group
                .iter()
                .find(|(group, _)| *group == entry.group())
                .unwrap();
            let allowed = EntryData {
                category_id,
                subcategory_id: Some(scene.company.subcategory),
                note: Some("Nota".into()),
                ..data
            };
            let saved = update(&scene, &scene.owner, &entry, 1, allowed.clone())
                .await
                .unwrap();
            assert!(*saved.entry.data() == allowed);
        }
    }

    #[tokio::test]
    async fn who_opens_one_side_of_a_transfer_changes_nothing_in_it() {
        let scene = Scene::new();
        let sent = scene.transfer().await;
        let noted = EntryData {
            note: Some("Nota".into()),
            ..sent.data().clone()
        };
        let refused = update(&scene, &scene.company_member, &sent, 1, noted).await;
        assert_eq!(status(refused), 403);
        assert_eq!(scene.stored(sent.id()), Some(sent));
    }

    #[tokio::test]
    async fn a_card_entry_is_not_settled_by_hand_and_strangers_find_nothing() {
        let scene = Scene::new();
        let entry = scene
            .store(&scene.company, scene.company.card_entry())
            .await;
        let settled = EntryData {
            status: EntryStatus::Settled,
            ..entry.data().clone()
        };
        let refused = update(&scene, &scene.owner, &entry, 1, settled.clone()).await;
        assert_eq!(field(refused).as_deref(), Some("status"));
        let refused = update(&scene, &owner(Uuid::now_v7()), &entry, 1, settled).await;
        assert_eq!(status(refused), 404);
    }
}
