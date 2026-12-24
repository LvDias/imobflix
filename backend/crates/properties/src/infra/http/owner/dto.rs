use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::ports::OwnerContact;
use crate::application::usecases::owner::PropertyOwners;

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Every owner the property has after saving, at most 10. Each one is a customer already registered. version is the one of the property"
)]
pub struct SetPropertyOwnersBody {
    pub version: i64,
    pub contact_ids: Vec<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "is_removed: the customer was taken out of the list of customers, and their page does not open"
)]
struct PropertyOwnerDto {
    contact_id: Uuid,
    name: String,
    #[schema(example = "+5562900000001")]
    whatsapp: String,
    is_removed: bool,
}

impl From<OwnerContact> for PropertyOwnerDto {
    fn from(owner: OwnerContact) -> Self {
        Self {
            contact_id: owner.id,
            name: owner.name,
            whatsapp: owner.whatsapp,
            is_removed: owner.is_removed,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct PropertyOwnersDto {
    property_version: i64,
    owners: Vec<PropertyOwnerDto>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyOwnersResponse {
    data: PropertyOwnersDto,
}

impl From<PropertyOwners> for PropertyOwnersResponse {
    fn from(of_property: PropertyOwners) -> Self {
        Self {
            data: PropertyOwnersDto {
                property_version: of_property.property_version,
                owners: of_property.owners.into_iter().map(Into::into).collect(),
            },
        }
    }
}
