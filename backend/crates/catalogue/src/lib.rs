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
    OfferPlaces, OfferReader, OfferSort, OwnProperty, PropertyTax, ReleasedAddress, SaveOffer,
    TaxPeriod,
};
pub use application::switches::{CatalogueSwitches, Creci, ListedAccount, ReadingLimits};
pub use context::{CatalogueContext, CataloguePorts};
pub use infra::database::{OwnCatalogue, OwnRequest, own_catalogue};
pub use infra::events::{OfferEndedConsumer, end_requests};
pub use infra::http::{ApiDoc, router};
pub use infra::jobs::{clean_up, erase_old_readings, keep_ending_requests};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("catalogue");
    migrator.dangerous_set_table_name("catalogue._sqlx_migrations");
    migrator.run(pool).await
}
