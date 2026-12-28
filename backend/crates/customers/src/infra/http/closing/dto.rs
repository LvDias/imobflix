use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::repositories::traits::HoldTakes;
use crate::application::usecases::closing::close::CloseDealRequest;
use crate::application::usecases::closing::lose::LoseDealRequest;
use crate::application::usecases::closing::reopen::ReopenDealRequest;
use crate::infra::http::deal::dto::{FeeBody, MissingToCloseDto};
use crate::infra::http::options::{LossReasonDto, iso_date};

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "What was agreed, replacing what the deal had. Anything empty comes back in the list of what is missing. A deal of the rental funnel takes only closed_on: it registers no rental and no commission"
)]
pub struct CloseDealBody {
    version: i64,
    #[schema(max_length = 200)]
    property_title: Option<String>,
    #[schema(minimum = 1)]
    sale_value_cents: Option<i64>,
    fee: Option<FeeBody>,
    #[serde(default, with = "iso_date::option")]
    closed_on: Option<Date>,
    /// The erasure_request_ids of the deal that the page warned about. A request left out is asked about instead of held.
    erasure_request_ids: Option<Vec<Uuid>>,
    /// hold.customer_leaves of the page. Without it, when a customer does leave, 422 and nothing changes.
    confirms_customer_leaves: Option<bool>,
    /// hold.deal_leaves of the page. Closing never takes the deal, so it asks for nothing here.
    confirms_deal_leaves: Option<bool>,
    /// hold.property_leaves of the page. Without it, when a property does leave, 422 and nothing changes.
    confirms_property_leaves: Option<bool>,
}

impl CloseDealBody {
    pub fn into_request(self, id: Uuid) -> Result<CloseDealRequest, UseCaseError> {
        Ok(CloseDealRequest {
            id,
            version: self.version,
            property_title: self.property_title,
            sale_value_cents: self.sale_value_cents,
            fee: self.fee.map(TryInto::try_into).transpose()?,
            closed_on: self.closed_on,
            erasure_request_ids: self.erasure_request_ids.unwrap_or_default(),
            confirmed: HoldTakes {
                deal: self.confirms_deal_leaves.unwrap_or_default(),
                customer: self.confirms_customer_leaves.unwrap_or_default(),
                property: self.confirms_property_leaves.unwrap_or_default(),
            },
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "text is required for the reason other, and refused for the rest")]
pub struct LoseDealBody {
    version: i64,
    reason: LossReasonDto,
    #[schema(max_length = 2000)]
    text: Option<String>,
    /// hold.customer_leaves of the page. Without it, when a customer does leave, 422 and nothing changes.
    confirms_customer_leaves: Option<bool>,
    /// hold.deal_leaves of the page. Without it, when the deal does leave, 422 and nothing changes.
    confirms_deal_leaves: Option<bool>,
    /// hold.property_leaves of the page. Without it, when a property does leave, 422 and nothing changes.
    confirms_property_leaves: Option<bool>,
}

impl LoseDealBody {
    pub fn into_request(self, id: Uuid) -> LoseDealRequest {
        LoseDealRequest {
            id,
            version: self.version,
            reason: self.reason.into(),
            text: self.text,
            confirmed: HoldTakes {
                deal: self.confirms_deal_leaves.unwrap_or_default(),
                customer: self.confirms_customer_leaves.unwrap_or_default(),
                property: self.confirms_property_leaves.unwrap_or_default(),
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ReopenDealBody {
    version: i64,
    stage_id: Uuid,
    #[schema(max_length = 2000)]
    reason: String,
}

impl ReopenDealBody {
    pub fn into_request(self, id: Uuid) -> ReopenDealRequest {
        ReopenDealRequest {
            id,
            version: self.version,
            stage_id: self.stage_id,
            reason: self.reason,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "missing comes only with the code closing_incomplete; every other 422 has the usual shape"
)]
pub struct CloseDealErrorBody {
    error: CloseDealErrorDetail,
}

#[derive(Serialize, ToSchema)]
struct CloseDealErrorDetail {
    #[schema(example = "closing_incomplete")]
    code: &'static str,
    message: &'static str,
    field: Option<String>,
    #[schema(required = false)]
    missing: MissingToCloseDto,
}

impl From<MissingToCloseDto> for CloseDealErrorBody {
    fn from(missing: MissingToCloseDto) -> Self {
        Self {
            error: CloseDealErrorDetail {
                code: "closing_incomplete",
                message: "Faltam dados para fechar o negócio.",
                field: None,
                missing,
            },
        }
    }
}
