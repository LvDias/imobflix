use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EntryDesk, EntryDetails};

pub struct GetEntryRequest {
    pub book_id: Uuid,
    pub id: Uuid,
}

pub struct GetEntryResponse {
    pub data: EntryDetails,
}

pub struct GetEntryUseCase {
    desk: EntryDesk,
}

impl GetEntryUseCase {
    pub fn new(desk: EntryDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetEntryRequest,
    ) -> Result<GetEntryResponse, UseCaseError> {
        let entry = self.desk.find(actor, request.book_id, request.id).await?;
        let data = self.desk.details_of(actor, request.book_id, entry).await?;
        Ok(GetEntryResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::entry::scene::{Scene, status};
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::EntryGroup;
    use crate::test_support::{actor, owner};

    async fn get(
        scene: &Scene,
        actor: &Actor,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<EntryDetails, UseCaseError> {
        GetEntryUseCase::new(scene.desk.clone())
            .handle(actor, GetEntryRequest { book_id, id })
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn an_entry_comes_with_the_names_of_what_it_uses() {
        let scene = Scene::new();
        let data = EntryData {
            subcategory_id: Some(scene.company.subcategory),
            account_id: Some(scene.company.account),
            ..scene.company.entry(EntryGroup::Redemption)
        };
        let entry = scene.store(&scene.company, data).await;
        let found = get(&scene, &scene.company_member, scene.book_id(), entry.id())
            .await
            .unwrap();
        assert_eq!(found.category, "Categoria redemption");
        assert_eq!(found.subcategory.as_deref(), Some("Subcategoria"));
        assert_eq!(found.account.as_deref(), Some("Conta"));
        assert_eq!(found.card, None);
        assert_eq!(found.entry, entry);
        assert!(!found.is_linked && !found.has_hidden_side);
    }

    #[tokio::test]
    async fn a_person_reaches_an_entry_only_through_its_own_open_book() {
        let scene = Scene::new();
        let data = scene.personal.entry(EntryGroup::Income);
        let entry = scene.store(&scene.personal, data).await;
        let personal = scene.personal.book.book_id;
        let bia = &scene.company_member;
        let stranger = owner(Uuid::now_v7());
        let nobody = actor(scene.owner.workspace_id(), &[]);
        for (person, book_id, expected) in [
            (&scene.owner, personal, 200),
            (&scene.owner, scene.book_id(), 404),
            (bia, personal, 404),
            (bia, scene.book_id(), 404),
            (&stranger, personal, 404),
            (&nobody, personal, 403),
        ] {
            let found = get(&scene, person, book_id, entry.id()).await;
            assert_eq!(status(found), expected);
        }
    }

    #[tokio::test]
    async fn who_opens_one_side_of_a_transfer_learns_nothing_of_the_other() {
        let scene = Scene::new();
        let sent = scene.transfer().await;
        let whole = get(&scene, &scene.owner, scene.book_id(), sent.id())
            .await
            .unwrap();
        assert_eq!(whole.entry, sent);
        assert!(whole.is_linked && !whole.has_hidden_side);

        let half = get(&scene, &scene.company_member, scene.book_id(), sent.id())
            .await
            .unwrap();
        assert!(half.is_linked && half.has_hidden_side);
        let expected = EntryData {
            description: "Transferência com outro livro".into(),
            note: None,
            external_reference: None,
            transfer_id: None,
            ..sent.data().clone()
        };
        assert!(*half.entry.data() == expected);
    }
}
