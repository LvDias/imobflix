// shortcut: every route still answers 404 and leaves the contract unread. It goes away with the last handler.
#![allow(dead_code)]

mod application;
mod context;
mod enterprise;
mod infra;

pub use application::fakes::InMemoryCatalogue;
pub use application::ports::{
    AccessNumber, AreaUnit, Broker, BrokerDirectory, CatalogueLimits, CataloguePhoto,
    CatalogueReader, Category, ChosenPhoto, City, DeskDraft, DeskFilter, DeskImage, DeskOffer,
    DeskPhoto, DeskRow, EpochCause, FullAddress, ImageSize, MissingItem, Offer, OfferAccess,
    OfferAudience, OfferCaptor, OfferCard, OfferDesk, OfferFilter, OfferHold, OfferPage,
    OfferPlaces, OfferReader, OfferSort, PropertyTax, ReleasedAddress, SaveOffer, TaxPeriod,
};
pub use application::switches::{CatalogueSwitches, Creci, ListedAccount, ReadingLimits};
pub use context::{CatalogueContext, CataloguePorts};
pub use infra::http::{ApiDoc, router};
