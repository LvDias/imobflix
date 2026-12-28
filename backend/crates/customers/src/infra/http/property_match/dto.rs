use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::PropertyOffer;
use crate::application::repositories::traits::{SearchingContact, StoredPropertySearch};
use crate::application::usecases::property_match::list_contacts::ListMatchingContactsResponse;
use crate::application::usecases::property_match::list_properties::ListMatchingPropertiesResponse;
use crate::enterprise::entities::PropertySearch;
use crate::infra::http::options::{SearchPurposeDto, SearchedCategoryDto};

#[derive(Serialize, Deserialize, ToSchema)]
#[schema(
    description = "What a customer looks for. Every field is optional, and none is a free text. With nothing filled, or only the purpose, it matches nothing"
)]
pub struct PropertySearchDto {
    purpose: Option<SearchPurposeDto>,
    /// Goes with the city.
    #[schema(example = "GO")]
    state: Option<String>,
    #[schema(max_length = 120)]
    city: Option<String>,
    /// Any of them, of that city.
    #[schema(max_items = 10)]
    districts: Vec<String>,
    /// Any of them.
    categories: Vec<SearchedCategoryDto>,
    #[schema(minimum = 1, maximum = 5)]
    bedrooms_from: Option<i16>,
    /// Of the sale or of the rent, by the purpose, which it needs.
    price_from_cents: Option<i64>,
    price_to_cents: Option<i64>,
}

impl From<PropertySearch> for PropertySearchDto {
    fn from(search: PropertySearch) -> Self {
        Self {
            purpose: search.purpose.map(Into::into),
            state: search.state,
            city: search.city,
            districts: search.districts,
            categories: search.categories.into_iter().map(Into::into).collect(),
            bedrooms_from: search.bedrooms_from,
            price_from_cents: search.price_from_cents,
            price_to_cents: search.price_to_cents,
        }
    }
}

impl From<PropertySearchDto> for PropertySearch {
    fn from(dto: PropertySearchDto) -> Self {
        Self {
            purpose: dto.purpose.map(Into::into),
            state: dto.state,
            city: dto.city,
            districts: dto.districts,
            categories: dto.categories.into_iter().map(Into::into).collect(),
            bedrooms_from: dto.bedrooms_from,
            price_from_cents: dto.price_from_cents,
            price_to_cents: dto.price_to_cents,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct StoredPropertySearchDto {
    version: i64,
    search: PropertySearchDto,
}

impl From<StoredPropertySearch> for StoredPropertySearchDto {
    fn from(stored: StoredPropertySearch) -> Self {
        Self {
            version: stored.version,
            search: stored.search.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertySearchResponse {
    pub data: Option<StoredPropertySearchDto>,
}

#[derive(Deserialize, ToSchema)]
pub struct SavePropertySearchBody {
    pub search: PropertySearchDto,
    /// Of the search on the screen. Null when there was none.
    pub version: Option<i64>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListMatchesQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
struct MatchingPropertyDto {
    id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    is_for_sale: bool,
    is_for_rent: bool,
    category: SearchedCategoryDto,
    state: String,
    city: String,
    district: String,
    bedrooms: Option<i16>,
    sale_price_cents: Option<i64>,
    /// Without condomínio and IPTU.
    rent_cents: Option<i64>,
}

impl From<PropertyOffer> for MatchingPropertyDto {
    fn from(offer: PropertyOffer) -> Self {
        Self {
            id: offer.id,
            code: offer.code,
            title: offer.title,
            is_for_sale: offer.is_for_sale,
            is_for_rent: offer.is_for_rent,
            category: offer.category.into(),
            state: offer.state,
            city: offer.city,
            district: offer.district,
            bedrooms: offer.bedrooms,
            sale_price_cents: offer.sale_price_cents,
            rent_cents: offer.rent_cents,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MatchingPropertyListResponse {
    data: Vec<MatchingPropertyDto>,
    meta: PageMeta,
}

impl From<ListMatchingPropertiesResponse> for MatchingPropertyListResponse {
    fn from(response: ListMatchingPropertiesResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct MatchingContactDto {
    contact_id: Uuid,
    name: String,
    /// The property satisfies every field that is filled: each one is a reason.
    search: PropertySearchDto,
}

impl From<SearchingContact> for MatchingContactDto {
    fn from(contact: SearchingContact) -> Self {
        Self {
            contact_id: contact.contact_id,
            name: contact.name,
            search: contact.search.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MatchingContactListResponse {
    data: Vec<MatchingContactDto>,
    /// False when the property is not available now. Nobody is listed or counted then.
    is_available: bool,
    meta: PageMeta,
}

impl From<ListMatchingContactsResponse> for MatchingContactListResponse {
    fn from(response: ListMatchingContactsResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            is_available: response.is_available,
            meta: response.meta,
        }
    }
}
