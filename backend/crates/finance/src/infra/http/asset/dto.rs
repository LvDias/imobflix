use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::asset::list::ListAssetsResponse;
use crate::enterprise::entities::{Asset, AssetData, NetWorth};
use crate::enterprise::value_objects::{Amount, AssetKind};
use crate::infra::http::dto::business_date;

#[derive(Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssetKindDto {
    Property,
    Vehicle,
    Equipment,
    Other,
}

impl From<AssetKind> for AssetKindDto {
    fn from(kind: AssetKind) -> Self {
        match kind {
            AssetKind::Property => Self::Property,
            AssetKind::Vehicle => Self::Vehicle,
            AssetKind::Equipment => Self::Equipment,
            AssetKind::Other => Self::Other,
        }
    }
}

impl From<AssetKindDto> for AssetKind {
    fn from(kind: AssetKindDto) -> Self {
        match kind {
            AssetKindDto::Property => Self::Property,
            AssetKindDto::Vehicle => Self::Vehicle,
            AssetKindDto::Equipment => Self::Equipment,
            AssetKindDto::Other => Self::Other,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "value is in cents")]
pub struct AssetDto {
    id: Uuid,
    version: i32,
    name: String,
    kind: AssetKindDto,
    value: i64,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    valued_on: Date,
    note: Option<String>,
    external_reference: Option<String>,
}

impl From<&Asset> for AssetDto {
    fn from(asset: &Asset) -> Self {
        let data = asset.data().clone();
        Self {
            id: asset.id(),
            version: asset.version(),
            name: data.name,
            kind: data.kind.into(),
            value: data.value.cents(),
            valued_on: data.valued_on,
            note: data.note,
            external_reference: data.external_reference,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct AssetResponse {
    data: AssetDto,
}

impl From<&Asset> for AssetResponse {
    fn from(asset: &Asset) -> Self {
        Self { data: asset.into() }
    }
}

#[derive(Serialize, ToSchema)]
pub struct AssetListResponse {
    data: Vec<AssetDto>,
    total: i64,
}

impl From<ListAssetsResponse> for AssetListResponse {
    fn from(response: ListAssetsResponse) -> Self {
        Self {
            data: response.data.iter().map(Into::into).collect(),
            total: response.total,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct AssetFields {
    #[schema(max_length = 60)]
    name: String,
    kind: AssetKindDto,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    value: i64,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    valued_on: Date,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true, max_length = 2000)]
    note: Option<String>,
}

impl AssetFields {
    fn data(self, external_reference: Option<String>) -> Result<AssetData, UseCaseError> {
        Ok(AssetData {
            name: self.name,
            kind: self.kind.into(),
            value: Amount::new("value", self.value)?,
            valued_on: self.valued_on,
            note: self.note,
            external_reference,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterAssetBody {
    pub action_id: Uuid,
    #[serde(flatten)]
    fields: AssetFields,
    #[schema(max_length = 100)]
    external_reference: Option<String>,
}

impl RegisterAssetBody {
    pub fn data(self) -> Result<AssetData, UseCaseError> {
        self.fields.data(self.external_reference)
    }
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateAssetBody {
    pub version: i32,
    #[serde(flatten)]
    fields: AssetFields,
}

impl UpdateAssetBody {
    pub fn data(self) -> Result<AssetData, UseCaseError> {
        self.fields.data(None)
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "In cents, without a sign: loans and card_debts are what is owed. net_worth may be negative"
)]
pub struct NetWorthDto {
    assets: i64,
    investments: i64,
    loans: i64,
    card_debts: i64,
    net_worth: i64,
}

#[derive(Serialize, ToSchema)]
pub struct NetWorthResponse {
    data: NetWorthDto,
}

impl From<NetWorth> for NetWorthResponse {
    fn from(worth: NetWorth) -> Self {
        Self {
            data: NetWorthDto {
                assets: worth.assets,
                investments: worth.investments,
                loans: worth.loans,
                card_debts: worth.card_debts,
                net_worth: worth.total(),
            },
        }
    }
}
