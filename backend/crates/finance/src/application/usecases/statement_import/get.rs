use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{StatementImportDesk, StatementPreview};

pub struct GetStatementImportRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub now: OffsetDateTime,
}

pub struct GetStatementImportResponse {
    pub data: StatementPreview,
}

pub struct GetStatementImportUseCase {
    desk: StatementImportDesk,
}

impl GetStatementImportUseCase {
    pub fn new(desk: StatementImportDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetStatementImportRequest,
    ) -> Result<GetStatementImportResponse, UseCaseError> {
        self.desk.book_access.open(actor, request.book_id).await?;
        let statement = self
            .desk
            .find(actor, request.book_id, request.id, request.now)
            .await?;
        Ok(GetStatementImportResponse {
            data: self.desk.preview(actor, statement).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::application::usecases::statement_import::scene::{NOW, OFX, Scene, status};
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, LineSituation};
    use crate::test_support::cents;

    #[tokio::test]
    async fn a_preview_is_only_of_who_created_it_in_its_book_for_24_hours() {
        let scene = Scene::new();
        let id = scene.upload(OFX).await.unwrap().statement.id;
        let use_case = GetStatementImportUseCase::new(scene.desk.clone());
        let read = async |person: &Actor, book_id, now| {
            let request = GetStatementImportRequest { book_id, id, now };
            status(use_case.handle(person, request).await)
        };
        let company = scene.company.book.book_id;
        let almost = NOW + Duration::hours(24) - Duration::SECOND;
        assert_eq!(read(&scene.owner, company, almost).await, 200);
        let expired = NOW + Duration::hours(24);
        assert_eq!(read(&scene.owner, company, expired).await, 404);
        assert_eq!(read(&scene.company_member, company, NOW).await, 404);
        let personal = scene.personal.book.book_id;
        assert_eq!(read(&scene.owner, personal, NOW).await, 404);
    }

    #[tokio::test]
    async fn the_similar_entry_hides_what_the_person_cannot_see_in_a_transfer() {
        let scene = Scene::new();
        let transfer_id = Some(Uuid::now_v7());
        let side = |catalog: &crate::test_support::Catalog, group| EntryData {
            date: NOW.date(),
            amount: cents(20_000),
            description: "Retirada para Pessoal".into(),
            origin: EntryOrigin::Transfer,
            transfer_id,
            ..catalog.entry(group)
        };
        let received = side(&scene.personal, EntryGroup::Income);
        scene.store(&scene.personal, received).await;
        let sent = side(&scene.company, EntryGroup::Withdrawal);
        let sent = scene.store(&scene.company, sent).await;
        for (person, expected) in [
            (&scene.owner, "Retirada para Pessoal"),
            (&scene.company_member, "Transferência com outro livro"),
        ] {
            let preview = scene.upload_as(person, OFX).await.unwrap();
            assert_eq!(preview.checked[1].situation, LineSituation::Similar);
            assert_eq!(preview.checked[1].similar, Some(sent.id()));
            let similar = &preview.similar[&sent.id()].entry;
            assert_eq!(similar.data().description, expected);
        }
    }
}
