use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::application::ports::{AreaUnit, Category, MissingItem, OfferHold, OfferSort, TaxPeriod};

macro_rules! option_dtos {
    ($($(#[$meta:meta])* $dto:ident = $option:ident { $($variant:ident),+ $(,)? })+) => {
        $(
            $(#[$meta])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
            #[serde(rename_all = "snake_case")]
            pub enum $dto {
                $($variant),+
            }

            impl From<$option> for $dto {
                fn from(option: $option) -> Self {
                    match option {
                        $($option::$variant => Self::$variant),+
                    }
                }
            }

            impl From<$dto> for $option {
                fn from(dto: $dto) -> Self {
                    match dto {
                        $($dto::$variant => Self::$variant),+
                    }
                }
            }
        )+
    };
}

option_dtos! {
    CatalogueCategoryDto = Category { Apartment, Studio, Flat, Loft, Penthouse, House, Townhouse, CondominiumHouse, Office, Store, FloorSlab, CommercialPoint, Lot, Land, Smallholding, CountryPlace, Farm }
    CatalogueAreaUnitDto = AreaUnit { SquareMeter, Hectare }
    CatalogueTaxPeriodDto = TaxPeriod { Monthly, Yearly }
    /// `area_desc` without a category is the same as `newest`.
    CatalogueSortDto = OfferSort { Newest, PriceAsc, PriceDesc, AreaDesc }
    /// `listed_creci`: the one of the profile is not the one that our team looked at. `creci_check`: our team suspended or refused it.
    CatalogueMissingItemDto = MissingItem { ProfessionalName, Document, Creci, ListedCreci, CreciCheck, Photo, Address, ServiceArea }
    /// Why the offer is out. `restored`: it came back from a backup and waits for the captor. `partners_not_confirmed`: another authorization, or another signed file, took the place of the one confirmed. `held`: by our team.
    CatalogueHoldDto = OfferHold { Restored, Sold, Rented, OffMarket, NoAuthorization, AuthorizationWithoutFile, PartnersNotConfirmed, NoPrice, NoPhoto, NotChecked, Held }
}

/// `chosen`: only the brokers of `readers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CatalogueAudienceDto {
    Everyone,
    Chosen,
}
