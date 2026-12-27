use serde::Serialize;
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::options::{
    SiteAreaUnitDto, SiteCategoryDto, SiteGuaranteeDto, SitePurposeDto, SiteTaxPeriodDto,
};
use crate::application::pages::{ListedPage, ListingWithSimilar};
use crate::application::ports::{
    Highlights, ListingCard, ListingFacets, PlaceCount, PropertyTax, Purpose, RentTerms, SaleTerms,
    SiteListing, SitePhoto,
};
use crate::enterprise::value_objects::listing_code::{code, slug};

/// Where the photos of an answer are read. In the preview the site may be off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoPlace {
    Public,
    Preview,
}

impl PhotoPlace {
    fn url(self, public_key: Uuid, width: u32) -> String {
        match self {
            Self::Public => format!("/api/public/site-photos/{public_key}/{width}"),
            Self::Preview => format!("/api/site/preview/photos/{public_key}/{width}"),
        }
    }

    pub fn portrait_url(self, portrait_key: Uuid, width: u32) -> String {
        match self {
            Self::Public => format!("/api/public/site-portraits/{portrait_key}/{width}"),
            Self::Preview => format!("/api/site/preview/portrait/{width}"),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteImageDto {
    pub width: u32,
    pub height: u32,
    /// WebP, in the same host.
    pub url: String,
}

#[derive(Serialize, ToSchema)]
pub struct SitePhotoDto {
    caption: Option<String>,
    /// From the smallest to the largest, never empty.
    images: Vec<SiteImageDto>,
}

impl SitePhotoDto {
    fn new(photo: SitePhoto, place: PhotoPlace) -> Self {
        Self {
            images: photo_images(&photo, place),
            caption: photo.caption,
        }
    }
}

pub fn photo_images(photo: &SitePhoto, place: PhotoPlace) -> Vec<SiteImageDto> {
    let images = photo.sizes.iter().map(|size| SiteImageDto {
        width: size.width,
        height: size.height,
        url: place.url(photo.public_key, size.width),
    });
    images.collect()
}

#[derive(Serialize, ToSchema)]
pub struct SiteSaleDto {
    price_cents: i64,
    accepts_financing: bool,
    accepts_exchange: bool,
}

impl From<SaleTerms> for SiteSaleDto {
    fn from(sale: SaleTerms) -> Self {
        Self {
            price_cents: sale.price_cents,
            accepts_financing: sale.accepts_financing,
            accepts_exchange: sale.accepts_exchange,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteRentDto {
    /// Of a month, without condominium fee and property tax.
    rent_cents: i64,
    /// The ones accepted. A contract takes only one of them. Empty: not informed.
    guarantees: Vec<SiteGuaranteeDto>,
    /// Null: not informed. A day that passed comes as it is.
    #[schema(format = Date)]
    available_from: Option<String>,
}

impl From<RentTerms> for SiteRentDto {
    fn from(rent: RentTerms) -> Self {
        Self {
            rent_cents: rent.rent_cents,
            guarantees: rent.guarantees.into_iter().map(Into::into).collect(),
            available_from: rent.available_from.map(|day| day.to_string()),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SitePropertyTaxDto {
    amount_cents: i64,
    period: SiteTaxPeriodDto,
}

impl From<PropertyTax> for SitePropertyTaxDto {
    fn from(tax: PropertyTax) -> Self {
        Self {
            amount_cents: tax.amount_cents,
            period: tax.period.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "sale and rent have only what is open now, and one of them is always there. Null does not say why. A null field was not informed"
)]
pub struct SiteListingCardDto {
    #[schema(example = "IM-0042")]
    code: String,
    /// The last part of the address of its page. It ends with the code, and only the code finds it.
    #[schema(example = "apartamento-de-3-quartos-setor-exemplo-im-0042")]
    slug: String,
    title: String,
    category: SiteCategoryDto,
    state: String,
    city: String,
    district: String,
    is_reserved: bool,
    #[schema(required = true)]
    sale: Option<SiteSaleDto>,
    #[schema(required = true)]
    rent: Option<SiteRentDto>,
    #[schema(example = "82.5")]
    private_area: Option<String>,
    #[schema(example = "82.5")]
    total_area: Option<String>,
    area_unit: SiteAreaUnitDto,
    bedrooms: Option<i16>,
    suites: Option<i16>,
    bathrooms: Option<i16>,
    parking_spaces: Option<i16>,
    cover: SitePhotoDto,
}

impl SiteListingCardDto {
    pub fn new(card: ListingCard, place: PhotoPlace) -> Self {
        Self {
            code: code(card.code_number),
            slug: slug(&card.title, card.code_number),
            title: card.title,
            category: card.category.into(),
            state: card.state,
            city: card.city,
            district: card.district,
            is_reserved: card.is_reserved,
            sale: card.sale.map(Into::into),
            rent: card.rent.map(Into::into),
            private_area: card.private_area.map(|area| area.normalize().to_string()),
            total_area: card.total_area.map(|area| area.normalize().to_string()),
            area_unit: card.area_unit.into(),
            bedrooms: card.bedrooms,
            suites: card.suites,
            bathrooms: card.bathrooms,
            parking_spaces: card.parking_spaces,
            cover: SitePhotoDto::new(card.cover, place),
        }
    }

    fn all(cards: Vec<ListingCard>, place: PhotoPlace) -> Vec<Self> {
        let cards = cards.into_iter();
        cards.map(|card| Self::new(card, place)).collect()
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteListingDto {
    #[serde(flatten)]
    card: SiteListingCardDto,
    description: Option<String>,
    condominium_fee_cents: Option<i64>,
    property_tax: Option<SitePropertyTaxDto>,
    rooms: Option<i16>,
    floors: Option<i16>,
    built_in: Option<i16>,
    furnished: Option<bool>,
    private_bathroom: Option<bool>,
    /// The cover is the first.
    photos: Vec<SitePhotoDto>,
    #[serde(with = "time::serde::rfc3339")]
    published_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
    /// Up to 3 of the same district, with a purpose in common.
    similar: Vec<SiteListingCardDto>,
}

impl SiteListingDto {
    pub fn new(listing: SiteListing, similar: Vec<ListingCard>, place: PhotoPlace) -> Self {
        let photos = listing.photos.into_iter();
        Self {
            card: SiteListingCardDto::new(listing.card, place),
            description: listing.description,
            condominium_fee_cents: listing.condominium_fee_cents,
            property_tax: listing.property_tax.map(Into::into),
            rooms: listing.rooms,
            floors: listing.floors,
            built_in: listing.built_in,
            furnished: listing.furnished,
            private_bathroom: listing.private_bathroom,
            photos: photos
                .map(|photo| SitePhotoDto::new(photo, place))
                .collect(),
            published_at: listing.published_at,
            changed_at: listing.changed_at,
            similar: SiteListingCardDto::all(similar, place),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteListingResponse {
    data: SiteListingDto,
}

impl SiteListingResponse {
    pub fn new(found: ListingWithSimilar, place: PhotoPlace) -> Self {
        Self {
            data: SiteListingDto::new(found.listing, found.similar, place),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SitePurposeCountDto {
    purpose: SitePurposeDto,
    count: u64,
}

impl From<(Purpose, u64)> for SitePurposeCountDto {
    fn from((purpose, count): (Purpose, u64)) -> Self {
        Self {
            purpose: purpose.into(),
            count,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct SiteCategoryCountDto {
    category: SiteCategoryDto,
    count: u64,
}

#[derive(Serialize, ToSchema)]
struct SitePlaceCountDto {
    name: String,
    count: u64,
}

impl From<PlaceCount> for SitePlaceCountDto {
    fn from(place: PlaceCount) -> Self {
        Self {
            name: place.name,
            count: place.count,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Counted in the whole purpose of the page, not in what the filters left")]
struct SiteListingFacetsDto {
    categories: Vec<SiteCategoryCountDto>,
    cities: Vec<SitePlaceCountDto>,
    districts: Vec<SitePlaceCountDto>,
}

impl From<ListingFacets> for SiteListingFacetsDto {
    fn from(facets: ListingFacets) -> Self {
        let categories = facets.categories.into_iter();
        let categories = categories.map(|(category, count)| SiteCategoryCountDto {
            category: category.into(),
            count,
        });
        Self {
            categories: categories.collect(),
            cities: facets.cities.into_iter().map(Into::into).collect(),
            districts: facets.districts.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteListingPageResponse {
    data: Vec<SiteListingCardDto>,
    meta: PageMeta,
    /// The one of the page. Sale and rent are never together.
    purpose: SitePurposeDto,
    /// The ones that the site has, each with its count.
    purposes: Vec<SitePurposeCountDto>,
    facets: SiteListingFacetsDto,
}

impl SiteListingPageResponse {
    pub fn new(listed: ListedPage, place: PhotoPlace) -> Self {
        Self {
            data: SiteListingCardDto::all(listed.page.items, place),
            meta: listed.meta,
            purpose: listed.purpose.into(),
            purposes: listed.purposes.into_iter().map(Into::into).collect(),
            facets: listed.page.facets.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteHighlightsDto {
    /// False: nobody chose them, and they are the last ones published.
    are_chosen: bool,
    listings: Vec<SiteListingCardDto>,
}

impl SiteHighlightsDto {
    pub fn new(highlights: Highlights, place: PhotoPlace) -> Self {
        Self {
            are_chosen: highlights.are_chosen,
            listings: SiteListingCardDto::all(highlights.items, place),
        }
    }
}
