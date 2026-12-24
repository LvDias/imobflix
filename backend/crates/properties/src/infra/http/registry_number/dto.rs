use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::registry_number::MaskedRegistryNumber;
use crate::application::usecases::registry_number::list_matches::ListRegistryNumberMatchesRequest;

#[derive(Deserialize, ToSchema)]
#[schema(description = "null or empty clears it. version is the one of the property")]
pub struct SetRegistryNumberBody {
    pub version: i64,
    #[schema(max_length = 40)]
    pub registry_number: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "except_id is the property being edited")]
pub struct RegistryNumberMatchesBody {
    #[schema(max_length = 40)]
    registry_number: Option<String>,
    except_id: Option<Uuid>,
}

impl From<RegistryNumberMatchesBody> for ListRegistryNumberMatchesRequest {
    fn from(body: RegistryNumberMatchesBody) -> Self {
        Self {
            registry_number: body.registry_number,
            except_id: body.except_id,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct MaskedRegistryNumberDto {
    property_version: i64,
    #[schema(example = "••.•45")]
    masked: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct RegistryNumberResponse {
    data: MaskedRegistryNumberDto,
}

impl From<MaskedRegistryNumber> for RegistryNumberResponse {
    fn from(number: MaskedRegistryNumber) -> Self {
        Self {
            data: MaskedRegistryNumberDto {
                property_version: number.property_version,
                masked: number.masked,
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
struct RevealedRegistryNumberDto {
    value: String,
}

#[derive(Serialize, ToSchema)]
pub struct RevealedRegistryNumberResponse {
    data: RevealedRegistryNumberDto,
}

impl From<String> for RevealedRegistryNumberResponse {
    fn from(value: String) -> Self {
        Self {
            data: RevealedRegistryNumberDto { value },
        }
    }
}
