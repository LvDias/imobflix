use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, READ};
use crate::application::repositories::traits::{AddressMatch, PropertyAddress};
use crate::application::scope::{Access, Scope};
use crate::enterprise::value_objects::text;

pub struct ListPropertyMatchesRequest {
    pub zip_code: Option<String>,
    pub number: Option<String>,
    pub street: Option<String>,
    pub complement: Option<String>,
    pub block: Option<String>,
    pub unit: Option<String>,
    pub except_id: Option<Uuid>,
}

pub struct ListPropertyMatchesResponse {
    pub data: Vec<AddressMatch>,
}

pub struct ListPropertyMatchesUseCase {
    desk: PropertyDesk,
}

impl ListPropertyMatchesUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPropertyMatchesRequest,
    ) -> Result<ListPropertyMatchesResponse, UseCaseError> {
        actor.require_change()?;
        actor.require(READ)?;

        let zip_code = text::zip_code(request.zip_code)?;
        let number = text::line("number", request.number, text::NUMBER)?;
        let street = text::line("street", request.street, 200)?;
        let complement = text::line("complement", request.complement, text::COMPLEMENT)?;
        let block = text::line("block", request.block, text::BLOCK)?;
        let unit = text::line("unit", request.unit, text::UNIT)?;
        let (Some(zip_code), Some(number)) = (zip_code, number) else {
            return Ok(ListPropertyMatchesResponse { data: Vec::new() });
        };
        let address = PropertyAddress {
            zip_code,
            number,
            street,
            complement,
            block,
            unit,
        };
        let matches = self.desk.property_repository.list_matches(
            Scope::from(actor).seen(Access::Everything),
            &address,
            request.except_id,
        );
        Ok(ListPropertyMatchesResponse {
            data: matches.await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::changes::PropertyChanges;
    use super::super::scene::{Scene, status};
    use super::*;

    #[tokio::test]
    async fn the_same_address_is_found_only_in_the_account_and_never_itself() {
        let scene = Scene::new();
        let text = |value: &str| Some(value.to_string());
        let changes = PropertyChanges {
            zip_code: Some(text("74000-000")),
            number: Some(text("10")),
            street: Some(text("Rua das Flores")),
            unit: Some(text("101")),
            ..PropertyChanges::default()
        };
        let saved = scene.register(&scene.owner, changes).await.unwrap();
        let id = saved.stored.property.record().id;
        let request = |unit: &str, except_id| ListPropertyMatchesRequest {
            zip_code: text("74.000-000"),
            number: text(" 10 "),
            street: None,
            complement: None,
            block: text(""),
            unit: text(unit),
            except_id,
        };
        let in_street = |street: &str| ListPropertyMatchesRequest {
            street: text(street),
            ..request("101", None)
        };
        let use_case = ListPropertyMatchesUseCase::new(scene.desk());
        for (actor, request, expected) in [
            (&scene.broker, request("101", None), 1),
            (&scene.broker, request("102", None), 0),
            (&scene.broker, request("", None), 1),
            (&scene.broker, request("101", Some(id)), 0),
            (&scene.stranger, request("101", None), 0),
            (
                &scene.broker,
                ListPropertyMatchesRequest {
                    number: None,
                    ..request("101", None)
                },
                0,
            ),
            (&scene.broker, in_street("Rua das Flores"), 1),
            (&scene.broker, in_street("Rua do Sol"), 0),
        ] {
            let found = use_case.handle(actor, request).await.unwrap().data;
            assert_eq!(found.len(), expected);
        }
        let refused = use_case.handle(&scene.finance, request("101", None)).await;
        assert_eq!(status(refused), 403);
    }
}
