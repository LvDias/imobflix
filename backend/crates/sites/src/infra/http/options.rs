use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::application::look::LookNotice;
use crate::application::ports::{
    AreaUnit, Category, Guarantee, ListingSort, MissingItem, PropertyHold, Purpose, PurposeHold,
    TaxPeriod,
};
use crate::enterprise::value_objects::{Accent, HighlightsSize, OpeningSize, ReadyLook};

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
    SitePurposeDto = Purpose { Sale, Rent }
    SiteCategoryDto = Category { Apartment, Studio, Flat, Loft, Penthouse, House, Townhouse, CondominiumHouse, Office, Store, FloorSlab, CommercialPoint, Lot, Land, Smallholding, CountryPlace, Farm }
    SiteGuaranteeDto = Guarantee { Deposit, Guarantor, RentInsurance, CapitalizationBond, InvestmentFundShares }
    SiteAreaUnitDto = AreaUnit { SquareMeter, Hectare }
    SiteTaxPeriodDto = TaxPeriod { Monthly, Yearly }
    /// `price_asc` and `price_desc`: the sale price or the rent, by the purpose of the page. `area_desc` without a category is the same as `newest`.
    SiteListingSortDto = ListingSort { Newest, PriceAsc, PriceDesc, AreaDesc }
    SiteMissingItemDto = MissingItem { ProfessionalName, Document, Creci, Photo, Address, ServiceArea }
    /// Why the property is out in every purpose. `not_checked`: nobody checked the texts and photos of the site.
    SitePropertyHoldDto = PropertyHold { Sold, Rented, OffMarket, NoPhoto, NotChecked }
    /// Why one purpose is out. The other one may go on.
    SitePurposeHoldDto = PurposeHold { NoPrice, NoAuthorization, AuthorizationForOtherPurpose, AuthorizationNotStarted, AuthorizationOver, AuthorizationWithoutFile }
    /// The colours that already have enough contrast with the text on them. A new site starts with `black`.
    SiteAccentDto = Accent { Black, Gray, Red, Orange, Mustard, Green, Blue, Purple, Pink }
    /// The templates of the product. A new site starts with `showcase`.
    SiteReadyLookDto = ReadyLook { Showcase, Portrait, Direct, Districts }
    SiteOpeningSizeDto = OpeningSize { Large, Small }
    SiteHighlightsSizeDto = HighlightsSize { FirstLarge, Equal, List }
    /// Why something of the template does not appear now. `few_listings`: fewer than 4, so without the search. `small_first_photo`: narrower than 1,024 px, so not large.
    SiteLookNoticeKindDto = LookNotice { NoPortrait, NoListings, FewListings, SmallFirstPhoto, NoPresentation, NoAreas }
}
