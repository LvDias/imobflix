use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{
    CatalogueCityDto, CatalogueImageDto, CatalogueOfferCardDto, CatalogueOfferDto,
    CatalogueOfferPageMeta, CatalogueOfferPageResponse, CatalogueOffersQuery, CataloguePhotoDto,
    CataloguePlacesDto, CataloguePlacesQuery, CataloguePropertyTaxDto,
};
use crate::application::ports::{Broker, CataloguePhoto, City, OfferCard, OfferFilter, OfferSort};
use crate::application::usecases::finding::{ShownOffer, ShownPage, ShownPlaces, captor};

const PER_PAGE: u32 = 12;
const LAST_PAGE: u32 = 10;

impl From<City> for CatalogueCityDto {
    fn from(city: City) -> Self {
        Self {
            state: city.state,
            name: city.name,
        }
    }
}

impl From<ShownPlaces> for CataloguePlacesDto {
    fn from(shown: ShownPlaces) -> Self {
        let places = shown.places;
        Self {
            cities: places.cities.into_iter().map(Into::into).collect(),
            first_city: shown.first_city.map(Into::into),
            categories: places.categories.into_iter().map(Into::into).collect(),
            districts: places.districts,
        }
    }
}

fn photo(offer_id: Uuid, photo: CataloguePhoto) -> CataloguePhotoDto {
    let key = photo.catalogue_key;
    let images = photo.sizes.into_iter().map(|size| CatalogueImageDto {
        width: size.width,
        height: size.height,
        url: format!(
            "/api/catalogue/offers/{offer_id}/photos/{key}/{}",
            size.width
        ),
    });
    CataloguePhotoDto {
        caption: photo.caption,
        images: images.collect(),
    }
}

fn area(area: Option<Decimal>) -> Option<String> {
    area.map(|area| area.normalize().to_string())
}

/// Field by field, so that a new one of the port is in no answer until somebody decides it.
fn card(card: OfferCard, captor: &Broker) -> CatalogueOfferCardDto {
    CatalogueOfferCardDto {
        id: card.offer_id,
        code: format!("IM-{:04}", card.code_number),
        title: card.title,
        category: card.category.into(),
        state: card.state,
        city: card.city,
        district: card.district,
        is_reserved: card.is_reserved,
        price_cents: card.price_cents,
        private_area: area(card.private_area),
        total_area: area(card.total_area),
        area_unit: card.area_unit.into(),
        bedrooms: card.bedrooms,
        suites: card.suites,
        bathrooms: card.bathrooms,
        parking_spaces: card.parking_spaces,
        captor: captor.into(),
        cover: photo(card.offer_id, card.cover),
    }
}

impl TryFrom<ShownPage> for CatalogueOfferPageResponse {
    type Error = UseCaseError;

    fn try_from(shown: ShownPage) -> Result<Self, UseCaseError> {
        let cards = shown.page.items.into_iter().map(|one| {
            let captor = captor(&shown.brokers, one.captor_workspace_id)?;
            Ok(card(one, captor))
        });
        Ok(Self {
            data: cards.collect::<Result<_, UseCaseError>>()?,
            meta: CatalogueOfferPageMeta {
                page: shown.number,
                per_page: PER_PAGE,
                total: shown.page.total,
                has_more: shown.page.has_more,
            },
        })
    }
}

impl From<ShownOffer> for CatalogueOfferDto {
    fn from(shown: ShownOffer) -> Self {
        let ShownOffer {
            offer,
            captor,
            is_mine,
        } = shown;
        let offer_id = offer.card.offer_id;
        let photos = offer.photos.into_iter();
        let holds = offer.holds.into_iter().filter(|_| is_mine);
        let tax = offer.property_tax.map(|tax| CataloguePropertyTaxDto {
            amount_cents: tax.amount_cents,
            period: tax.period.into(),
        });
        Self {
            card: card(offer.card, &captor),
            description: offer.description,
            accepts_financing: offer.accepts_financing,
            accepts_exchange: offer.accepts_exchange,
            condominium_fee_cents: offer.condominium_fee_cents,
            property_tax: tax,
            rooms: offer.rooms,
            floors: offer.floors,
            built_in: offer.built_in,
            furnished: offer.furnished,
            private_bathroom: offer.private_bathroom,
            photos: photos.map(|one| photo(offer_id, one)).collect(),
            captor_cities: captor.cities.into_iter().map(Into::into).collect(),
            offered_on: offer.offered_on.to_string(),
            is_mine,
            holds: holds.map(Into::into).collect(),
            // shortcut: always null, until the requests of the address are written.
            request: None,
        }
    }
}

fn invalid(field: &str) -> UseCaseError {
    UseCaseError::validation(field, "Parâmetros de consulta inválidos.")
}

fn city(state: String, name: String) -> Result<City, UseCaseError> {
    if state.trim().is_empty() {
        return Err(invalid("state"));
    }
    if name.trim().is_empty() {
        return Err(invalid("city"));
    }
    Ok(City { state, name })
}

impl CataloguePlacesQuery {
    pub fn asked(self) -> Result<Option<City>, UseCaseError> {
        match (self.state, self.city) {
            (Some(state), Some(name)) => city(state, name).map(Some),
            (None, None) => Ok(None),
            (None, Some(_)) => Err(invalid("state")),
            (Some(_), None) => Err(invalid("city")),
        }
    }
}

impl CatalogueOffersQuery {
    pub fn asked(self) -> Result<(OfferFilter, u32), UseCaseError> {
        let page = self.page.unwrap_or(1);
        if !(1..=LAST_PAGE).contains(&page) {
            return Err(invalid("page"));
        }
        for (field, price) in [
            ("min_price_cents", self.min_price_cents),
            ("max_price_cents", self.max_price_cents),
        ] {
            if price.is_some_and(|price| price < 0) {
                return Err(invalid(field));
            }
        }
        for (field, least) in [
            ("min_bedrooms", self.min_bedrooms),
            ("min_parking_spaces", self.min_parking_spaces),
        ] {
            if least.is_some_and(|least| !(1..=4).contains(&least)) {
                return Err(invalid(field));
            }
        }
        // An area of a lot and one of a flat do not compare.
        let sort = match self.sort.map(OfferSort::from) {
            Some(OfferSort::AreaDesc) if self.category.is_none() => OfferSort::Newest,
            sort => sort.unwrap_or_default(),
        };
        let filter = OfferFilter {
            city: city(self.state, self.city)?,
            category: self.category.map(Into::into),
            district: self.district,
            min_price_cents: self.min_price_cents,
            max_price_cents: self.max_price_cents,
            min_bedrooms: self.min_bedrooms,
            min_parking_spaces: self.min_parking_spaces,
            sort,
        };
        Ok((filter, page))
    }
}
