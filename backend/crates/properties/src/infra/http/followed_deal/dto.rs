use serde::Serialize;
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::ports::FollowedDeal;
use crate::application::repositories::traits::CapturedProperty;
use crate::infra::http::options::FollowedStageDto;

#[derive(Serialize, ToSchema)]
#[schema(
    description = "A deal of somebody else, as the captor of its property follows it. since is null when the deal entered the stage before the date was kept. customer_name is the first name and the last initial of the buyer, null without one that the account still shows"
)]
pub struct FollowedDealDto {
    stage: FollowedStageDto,
    #[serde(with = "time::serde::rfc3339::option")]
    since: Option<OffsetDateTime>,
    #[schema(example = "Rui I.")]
    customer_name: Option<String>,
}

impl From<FollowedDeal> for FollowedDealDto {
    fn from(deal: FollowedDeal) -> Self {
        Self {
            stage: deal.stage.into(),
            since: deal.since,
            customer_name: deal.customer_name,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct FollowedDealListResponse {
    data: Vec<FollowedDealDto>,
    meta: PageMeta,
}

impl FollowedDealListResponse {
    pub fn new(deals: Vec<FollowedDeal>, meta: PageMeta) -> Self {
        Self {
            data: deals.into_iter().map(Into::into).collect(),
            meta,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "The other fields are as in FollowedDealDto")]
struct MyFollowedDealDto {
    property_id: Uuid,
    #[schema(example = "IM-0017")]
    code: String,
    title: String,
    stage: FollowedStageDto,
    #[serde(with = "time::serde::rfc3339::option")]
    since: Option<OffsetDateTime>,
    customer_name: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct MyFollowedDealListResponse {
    data: Vec<MyFollowedDealDto>,
}

impl From<Vec<(CapturedProperty, FollowedDeal)>> for MyFollowedDealListResponse {
    fn from(deals: Vec<(CapturedProperty, FollowedDeal)>) -> Self {
        let deals = deals.into_iter().map(|(property, deal)| MyFollowedDealDto {
            property_id: property.id,
            code: property.code,
            title: property.title,
            stage: deal.stage.into(),
            since: deal.since,
            customer_name: deal.customer_name,
        });
        Self {
            data: deals.collect(),
        }
    }
}
