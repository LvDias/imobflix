mod application;
mod context;
mod enterprise;
mod infra;

pub use application::door::{SiteAccounts, SiteSwitches};
pub use application::portraits::erase_portraits;
pub use application::ports::{
    AreaUnit, Broker, BrokerCreci, BrokerDirectory, Category, ChosenPhoto, DraftPhoto,
    FormSettings, Guarantee, Highlights, ImageSize, InterestProperty, KeyedPhoto, LeadInterest,
    ListingAddress, ListingCard, ListingCounts, ListingDesk, ListingDraft, ListingFacets,
    ListingFilter, ListingPage, ListingRow, ListingRowFilter, ListingSort, MissingItem, PlaceCount,
    PortraitPreparer, PreparedImage, PropertyHold, PropertyTax, Purpose, PurposeHold, PurposeState,
    RentTerms, SaleTerms, SaveFormSettings, SaveListing, ShownCounts, ShownForm, ShownPhoto,
    SiteForm, SiteLead, SiteListing, SiteListings, SitePhoto, TaxPeriod, TemporaryImage,
};
pub use context::{SitePorts, SitesContext};
pub use infra::database::{erase_site, retire_addresses};
pub use infra::http::{ApiDoc, router};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("sites");
    migrator.dangerous_set_table_name("sites._sqlx_migrations");
    migrator.run(pool).await
}
