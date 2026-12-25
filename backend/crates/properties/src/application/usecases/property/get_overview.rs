use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ListingDetails, PropertyDesk, READ};
use crate::application::repositories::traits::StoredProperty;

pub struct GetPropertyOverviewRequest {
    pub id: Uuid,
}

pub struct GetPropertyOverviewResponse {
    pub stored: StoredProperty,
    pub listing: ListingDetails,
}

/// What the whole team of an agency reads. An individual account has only the whole property.
pub struct GetPropertyOverviewUseCase {
    desk: PropertyDesk,
}

impl GetPropertyOverviewUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPropertyOverviewRequest,
    ) -> Result<GetPropertyOverviewResponse, UseCaseError> {
        actor.require(READ)?;

        let (stored, _) = self.desk.seen(actor, request.id).await?;
        let listing = self.desk.listing(actor, &stored).await?;
        let listing = listing.ok_or(UseCaseError::NotFound("property"))?;
        Ok(GetPropertyOverviewResponse { stored, listing })
    }
}

#[cfg(test)]
mod tests {
    use super::super::changes::PropertyChanges;
    use super::super::scene::{Scene, status};
    use super::super::{MANAGE, READ_DOCUMENTS, WRITE};
    use super::*;
    use crate::enterprise::value_objects::BelongsTo;

    #[tokio::test]
    async fn a_colleague_reads_only_the_overview_of_the_one_of_the_agency() {
        let scene = Scene::new();
        let captor = scene
            .in_agency("Captadora", &[READ, WRITE, READ_DOCUMENTS])
            .await;
        let owner = scene
            .in_agency("Titular", &[READ, WRITE, MANAGE, READ_DOCUMENTS])
            .await;
        let colleague = scene
            .in_agency("Colega", &[READ, WRITE, READ_DOCUMENTS])
            .await;
        let assistant = scene.in_agency("Assistente", &[READ, WRITE]).await;
        for (side, overview, written) in [
            (BelongsTo::Agency, None, 403),
            (BelongsTo::Captor, Some(404), 404),
        ] {
            let created = scene.register_for(&captor, Some(side)).await.unwrap();
            let id = created.stored.property.record().id;
            for (reader, is_captor) in [(&captor, true), (&owner, false)] {
                let listing = scene.get(reader, id).await.unwrap().listing.unwrap();
                let expected = ListingDetails {
                    belongs_to: side,
                    captor: Some("Captadora".into()),
                    following_captor_id: captor.agency_member_id(),
                    is_captor,
                    sees_everything: true,
                    can_edit: true,
                    // Who manages the account, and only of the agency's own (criterion 45).
                    can_change_captor: !is_captor && side == BelongsTo::Agency,
                };
                assert_eq!(listing, expected);
                assert_eq!(scene.overview(reader, id).await.unwrap().listing, expected);
            }
            for reader in [&colleague, &assistant] {
                assert_eq!(status(scene.get(reader, id).await), 404);
                let changed = scene.update(reader, id, 1, PropertyChanges::default());
                assert_eq!(status(changed.await), written);
                assert_eq!(status(scene.remove(reader, id, 1).await), written);
                let read = scene.overview(reader, id).await;
                match overview {
                    Some(refused) => assert_eq!(status(read), refused),
                    None => {
                        let listing = read.unwrap().listing;
                        assert_eq!(listing.captor.as_deref(), Some("Captadora"));
                        assert!(!listing.is_captor && !listing.sees_everything);
                        assert!(!listing.can_edit);
                        assert!(!listing.can_change_captor);
                    }
                }
            }
            assert_eq!(status(scene.overview(&scene.stranger, id).await), 404);
        }
    }

    #[tokio::test]
    async fn an_individual_account_has_no_overview() {
        let scene = Scene::new();
        let id = scene.registered().await;
        assert!(scene.get(&scene.owner, id).await.unwrap().listing.is_none());
        assert_eq!(status(scene.overview(&scene.owner, id).await), 404);
        assert_eq!(status(scene.overview(&scene.finance, id).await), 403);
    }

    #[tokio::test]
    async fn only_who_can_be_a_captor_registers_and_says_whose_it_is() {
        let scene = Scene::new();
        let captor = scene
            .in_agency("Captadora", &[READ, WRITE, READ_DOCUMENTS])
            .await;
        let assistant = scene.in_agency("Assistente", &[READ, WRITE]).await;
        assert_eq!(status(scene.register_for(&captor, None).await), 422);
        let side = Some(BelongsTo::Agency);
        assert_eq!(status(scene.register_for(&assistant, side).await), 403);
        assert_eq!(status(scene.register_for(&scene.owner, side).await), 422);
        assert!(scene.properties.events().is_empty());
        scene.register_for(&captor, side).await.unwrap();
        let recorded = scene.properties.events()[0].payload.to_string();
        assert!(recorded.contains("belongs_to"), "{recorded}");
        assert!(recorded.contains("captor_member_id"), "{recorded}");
        assert!(!recorded.contains("Captadora"), "{recorded}");
    }
}
