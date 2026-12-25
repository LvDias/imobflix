use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::{PropertyDirectory, RegisteredProperty};

const READ_PROPERTIES: &str = "property:read";

pub async fn property_to_link(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    id: Uuid,
) -> Result<RegisteredProperty, UseCaseError> {
    let refuse = |message| UseCaseError::validation("property_id", message);
    if actor.agency_member_id().is_some() {
        return Err(refuse("Este imóvel não está mais cadastrado."));
    }
    actor.require(READ_PROPERTIES)?;
    let property = properties
        .find(actor, id)
        .await?
        .filter(|property| !property.is_removed && !property.is_anonymized)
        .ok_or_else(|| refuse("Este imóvel não está mais cadastrado."))?;
    if !property.is_for_sale {
        return Err(refuse(
            "Este imóvel é só para locação. Por enquanto, os negócios são só de venda.",
        ));
    }
    Ok(property)
}

pub async fn linked_property(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    id: Option<Uuid>,
) -> Result<Option<RegisteredProperty>, UseCaseError> {
    match id {
        Some(id)
            if actor.agency_member_id().is_none() && actor.require(READ_PROPERTIES).is_ok() =>
        {
            properties.find(actor, id).await
        }
        _ => Ok(None),
    }
}
