use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct CatalogueCreciDto {
    #[schema(example = "00000")]
    pub number: String,
    #[schema(example = "GO")]
    pub state: String,
    /// A company has the letter J after the number.
    pub is_company: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Another broker. Never an id, a phone or a photo")]
pub struct CatalogueBrokerDto {
    pub professional_name: String,
    pub creci: CatalogueCreciDto,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Both whole. Compared only by letters and digits, without case and the zeros on the left"
)]
pub struct CatalogueCreciBody {
    #[schema(max_length = 30)]
    pub number: String,
    #[schema(min_length = 2, max_length = 2)]
    pub state: String,
}
