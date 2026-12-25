use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use super::changes::PropertyChanges;
use super::{PropertyDesk, PropertyDetails, WRITE};
use crate::application::audit;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Property, PropertyData};
use crate::enterprise::value_objects::{BelongsTo, Category, Purpose};

pub struct RegisterPropertyRequest {
    pub action_id: Uuid,
    pub purpose: Purpose,
    pub category: Category,
    pub belongs_to: Option<BelongsTo>,
    pub place: [String; 3],
    pub changes: PropertyChanges,
}

pub struct RegisterPropertyResponse {
    pub data: PropertyDetails,
}

pub struct RegisterPropertyUseCase {
    desk: PropertyDesk,
}

impl RegisterPropertyUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPropertyRequest,
    ) -> Result<RegisterPropertyResponse, UseCaseError> {
        actor.require(WRITE)?;
        let listing = Scope::from(actor).listing(request.belongs_to)?;

        let data = PropertyData::new(request.purpose, request.category, request.place);
        let property = Property::new(
            actor.workspace_id(),
            self.desk.member_id(actor).await?,
            listing,
            request.changes.apply(data),
            clock::business_date(clock::now()),
        )?;
        let audit = audit::registered(actor, &property)?;
        let repository = &self.desk.property_repository;
        let id = repository
            .register(&property, request.action_id, audit)
            .await?;
        let data = self.desk.details(actor, id).await?;
        Ok(RegisterPropertyResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;
    use crate::enterprise::value_objects::Status;

    #[tokio::test]
    async fn five_fields_are_enough_and_each_account_counts_its_own_codes() {
        let scene = Scene::new();
        for (actor, code) in [
            (&scene.owner, "IM-0001"),
            (&scene.broker, "IM-0002"),
            (&scene.stranger, "IM-0001"),
        ] {
            let property = scene.register(actor, PropertyChanges::default()).await;
            let property = property.unwrap().stored.property;
            assert_eq!(property.code(), code);
            assert_eq!(property.record().status, Status::Available);
        }
        let refused = scene.register(&scene.finance, PropertyChanges::default());
        assert_eq!(status(refused.await), 403);
        assert_eq!(scene.properties.events().len(), 3);
    }

    #[tokio::test]
    async fn the_audit_has_the_prices_and_nothing_of_the_address_or_the_notes() {
        let scene = Scene::new();
        let text = |value: &str| Some(Some(value.to_string()));
        let changes = PropertyChanges {
            sale_price_cents: Some(Some(45_000_000)),
            manual_title: text("Título inventado"),
            street: text("Rua Inventada"),
            private_notes: text("Nota inventada"),
            ..PropertyChanges::default()
        };
        scene.register(&scene.owner, changes).await.unwrap();
        let recorded = scene.properties.events()[0].payload.to_string();
        assert!(recorded.contains("45000000"), "{recorded}");
        assert!(!recorded.contains("nventad"), "{recorded}");
    }

    #[tokio::test]
    async fn a_repeated_action_answers_the_first_property_and_takes_no_code() {
        let scene = Scene::new();
        let action_id = Uuid::now_v7();
        let ids = [
            scene.act(&scene.owner, action_id).await,
            scene.act(&scene.owner, action_id).await,
            scene.act(&scene.stranger, action_id).await,
        ]
        .map(|created| created.unwrap().stored.property.record().id);
        assert_eq!(ids[0], ids[1]);
        assert_ne!(ids[0], ids[2]);
        assert_eq!(scene.properties.events().len(), 2);
        let next = scene.register(&scene.owner, PropertyChanges::default());
        assert_eq!(next.await.unwrap().stored.property.code(), "IM-0002");
    }
}
