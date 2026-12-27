use shared_kernel::{Actor, Channel, UseCaseError};
use uuid::Uuid;

use crate::application::ports::{
    FloorPlanLink, PropertyDirectory, RegisteredDevelopment, RegisteredFloorPlan,
    RegisteredProperty, RegisteredUnit,
};
use crate::enterprise::entities::Property;
use crate::enterprise::value_objects::text::{SHORT, TITLE};

const READ_PROPERTIES: &str = "property:read";
const NO_DEVELOPMENT: &str = "Este empreendimento não está mais cadastrado.";
pub const ONE_LINK: &str = "Escolha um imóvel ou um empreendimento, não os dois.";
pub const PLAN_WITHOUT_DEVELOPMENT: &str = "Escolha primeiro o empreendimento desta planta.";

pub fn no_link_in_a_rental() -> UseCaseError {
    UseCaseError::validation(
        "property_id",
        "Por enquanto, um negócio de locação não é ligado ao cadastro de imóveis. Escreva o título do imóvel.",
    )
}

pub async fn property_to_link(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    id: Uuid,
) -> Result<RegisteredProperty, UseCaseError> {
    let refuse = |message| UseCaseError::validation("property_id", message);
    actor.require(READ_PROPERTIES)?;
    let property = properties
        .find(actor, id)
        .await?
        .filter(|property| !(property.is_removed || property.is_anonymized))
        .ok_or_else(|| refuse("Este imóvel não está mais cadastrado."))?;
    if property.is_leaving {
        return Err(refuse(
            "Este imóvel vai sair com o corretor e não pode ser ligado a outro negócio.",
        ));
    }
    if !property.is_for_sale {
        return Err(refuse(
            "Este imóvel é só para locação. Por enquanto, os negócios são só de venda.",
        ));
    }
    Ok(property)
}

/// In an agency, one that was removed is as one that the person does not see any more: the answer says neither.
pub async fn linked_property(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    id: Option<Uuid>,
) -> Result<Option<RegisteredProperty>, UseCaseError> {
    let Some(id) = id.filter(|_| actor.require(READ_PROPERTIES).is_ok()) else {
        return Ok(None);
    };
    let found = properties.find(actor, id).await?;
    let is_hidden = |property: &RegisteredProperty| {
        actor.agency_member_id().is_some() && (property.is_removed || property.is_anonymized)
    };
    Ok(found.filter(|property| !is_hidden(property)))
}

pub fn sees_developments(properties: &dyn PropertyDirectory, actor: &Actor) -> bool {
    require_developments(properties, actor, "development_id").is_ok()
}

/// Before anything that names a development or a floor plan, also to take the link away.
pub fn require_developments(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    field: &str,
) -> Result<(), UseCaseError> {
    if actor.channel() != Channel::Web {
        return Err(UseCaseError::Forbidden);
    }
    actor.require(READ_PROPERTIES)?;
    if actor.agency_member_id().is_some() || !properties.has_developments() {
        return Err(UseCaseError::validation(field, NO_DEVELOPMENT));
    }
    Ok(())
}

/// The caller already called `require_developments`.
pub async fn development_to_link(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    id: Uuid,
    floor_plan_id: Option<Uuid>,
) -> Result<RegisteredDevelopment, UseCaseError> {
    let development = properties
        .find_development(actor, id, floor_plan_id)
        .await?
        .filter(|development| !development.is_removed)
        .ok_or_else(|| UseCaseError::validation("development_id", NO_DEVELOPMENT))?;
    let has_plan = development
        .floor_plan
        .as_ref()
        .is_some_and(|plan| !plan.is_removed);
    if floor_plan_id.is_some() && !has_plan {
        return Err(UseCaseError::validation(
            "floor_plan_id",
            "Esta planta não está mais cadastrada.",
        ));
    }
    Ok(development)
}

/// What the deal takes from a unit that is being linked. The caller already called `require_developments`.
pub async fn unit_to_link(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    link: [Option<Uuid>; 2],
    id: Uuid,
) -> Result<RegisteredUnit, UseCaseError> {
    let refuse = |message| UseCaseError::validation("unit_id", message);
    let [Some(development_id), Some(floor_plan_id)] = link else {
        return Err(refuse("Escolha primeiro a planta desta unidade."));
    };
    properties
        .find_unit(actor, development_id, id)
        .await?
        .filter(|unit| unit.floor_plan_id == floor_plan_id)
        .ok_or_else(|| refuse("Esta unidade não está mais nesta planta."))
}

pub async fn linked_development(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    link: &Property,
) -> Result<Option<RegisteredDevelopment>, UseCaseError> {
    match link.development_id {
        Some(id) if sees_developments(properties, actor) => {
            properties
                .find_development(actor, id, link.floor_plan_id)
                .await
        }
        _ => Ok(None),
    }
}

/// Of the cards, without the ones of a removed development.
pub async fn linked_floor_plans(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    ids: Vec<Uuid>,
) -> Result<Vec<FloorPlanLink>, UseCaseError> {
    if ids.is_empty() || !sees_developments(properties, actor) {
        return Ok(Vec::new());
    }
    properties.list_floor_plans(actor, &ids).await
}

/// What the person wrote as the floor plan. The name of the linked one, also of a removed one, was copied.
pub async fn typed_floor_plan(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    link: &Property,
) -> Result<Option<String>, UseCaseError> {
    let linked = linked_development(properties, actor, link).await?;
    let copied = linked
        .and_then(|development| development.floor_plan)
        .map(|plan| clipped(&plan.name, SHORT));
    Ok(link
        .floor_plan
        .clone()
        .filter(|_| link.floor_plan != copied))
}

/// `typed` is the floor plan that the deal keeps while none is chosen.
pub fn copy_of(development: &RegisteredDevelopment, typed: Option<String>) -> Property {
    let plan = development.floor_plan.as_ref();
    let of_plan = |plan: &RegisteredFloorPlan| (plan.property_use, plan.property_type.clone());
    let (property_use, property_type) = plan.map_or_else(
        || (development.property_use, development.property_type.clone()),
        of_plan,
    );
    let title = match plan {
        Some(plan) => format!("{}, {}", development.name, plan.name),
        None => development.name.clone(),
    };
    Property {
        id: None,
        development_id: Some(development.id),
        floor_plan_id: plan.map(|plan| plan.id),
        unit_id: None,
        title: Some(clipped(&title, TITLE)),
        development: Some(clipped(&development.name, SHORT)),
        floor_plan: plan.map(|plan| clipped(&plan.name, SHORT)).or(typed),
        property_use,
        property_type: Some(property_type),
    }
}

/// The price of the floor plan, only while its price list is in force.
pub fn price_of(development: &RegisteredDevelopment) -> Option<i64> {
    let price = development.floor_plan.as_ref()?.price?;
    price.is_in_force.then_some(price.price_cents)
}

/// The names of a registration are longer than what a deal keeps.
fn clipped(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}
