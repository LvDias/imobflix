/// A property for sale and for rent has both, and each one is shown or not by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Sale,
    Rent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Apartment,
    Studio,
    Flat,
    Loft,
    Penthouse,
    House,
    Townhouse,
    CondominiumHouse,
    Office,
    Store,
    FloorSlab,
    CommercialPoint,
    Lot,
    Land,
    Smallholding,
    CountryPlace,
    Farm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guarantee {
    Deposit,
    Guarantor,
    RentInsurance,
    CapitalizationBond,
    InvestmentFundShares,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaUnit {
    SquareMeter,
    Hectare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxPeriod {
    Monthly,
    Yearly,
}

/// The price is the one of the purpose of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListingSort {
    #[default]
    Newest,
    PriceAsc,
    PriceDesc,
    AreaDesc,
}

/// What the profile of the broker still needs before a site of theirs may be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingItem {
    ProfessionalName,
    Document,
    Creci,
    Photo,
    Address,
    ServiceArea,
    /// Our team has to check the CRECI, for the first time or again.
    CreciCheck,
}

/// Why a chosen property is out of the site in every purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyHold {
    Sold,
    Rented,
    OffMarket,
    NoPhoto,
    NotChecked,
}

/// Why one purpose of it is out. The other one may go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurposeHold {
    NoPrice,
    NoAuthorization,
    AuthorizationForOtherPurpose,
    AuthorizationNotStarted,
    AuthorizationOver,
    AuthorizationWithoutFile,
}
