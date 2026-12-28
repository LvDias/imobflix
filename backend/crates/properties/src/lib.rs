mod application;
mod context;
mod enterprise;
mod infra;

pub use application::people::Entering;
pub use application::ports::PreparedVersion;
pub use application::ports::{
    Disk, DiskSpace, FollowedDeal, FollowedDeals, Member, MemberDirectory, OwnerContact,
    OwnerDirectory, PhotoSpace, RevealLimit, SpaceAlert, SpaceWarning, UnseenPerson,
};
pub use application::repositories::traits::{
    ChosenPhoto, DraftPhoto, FoundListings, KeyedPhoto, ListingAddress, ListingCard, ListingCounts,
    ListingDraft, ListingFacets, ListingFilter, ListingRow, ListingRowFilter, ListingSort,
    PlaceCount, PropertyTax, PurposeState, RentTerms, SaleTerms, ShownCounts, ShownPhoto,
    SiteListing, SitePhoto,
};
pub use application::scope::CatalogueViewer;
pub use application::usecases::property::numbers::{
    Counted, PropertyMeasure, PropertyNumbers, PropertyNumbersUseCase,
};
pub use application::usecases::rental_month::numbers::RentalMonthNumbersUseCase;
pub use application::usecases::rental_month::sum_account::SumAccountMonthsResponse;
pub use application::usecases::site_listing::get_draft::GetSiteListingDraftResponse;
pub use application::usecases::site_listing::list::ListSiteListingsResponse;
pub use application::usecases::site_listing::published::PublishedListings;
pub use application::usecases::site_listing::save::SaveSiteListingRequest;
pub use application::usecases::site_listing::{
    ListingRowView, SiteListingUseCases, TemporaryImages,
};
pub use context::PropertiesContext;
pub use enterprise::entities::{
    DealStanding, MonthSums, Photo, PhotoRecord, ReferralState, RentalMonth,
};
pub use enterprise::value_objects::{
    AreaUnit, BuildingUse, Category, FollowedStage, Guarantee, PhotoVersion, PriceKind,
    PropertyHold, Purpose, PurposeHold, TaxPeriod,
};
pub use infra::database::ownership::{
    AllAuthorizationsGiven, ArrivedFiles, ArrivingFile, ArrivingPhoto, ArrivingProperty,
    AuthorizationsGiven, CaptorLeaving, CapturedProperty, CopiedPropertyFile, DepartedProperty,
    ErasedProperties, FilesOfProperty, GivenAuthorization, KeptFile, KeptOriginals, KeptPhotos,
    LandlordMonth, LandlordTerms, OwnedDocument, OwnedPhoto, OwnedProperty, OwnedPropertyData,
    PartyAdjustment, PartyMonth, PartyRental, PartyRentalData, PartyRentalFile, PendingRental,
    PersonOnTheWay, PropertyArrival, PropertyFile, PropertyFileOutside, PropertyLoss,
    PropertyOutside, PropertyPackage, PropertyToCopy, ReceivedReferral, ReferralChangeReason,
    RentalLink, RentalTransfer, RentalsOnTheWay, SentReferral, SentRentalFile, StoredPropertyFile,
    TenantMonth, TenantReceipt, accept_losses, arrive_photo, arrive_property, captor_leaves,
    captors_naming, count_given, count_kept_originals, count_kept_photos, erase_from_packages,
    erase_original, erase_owner, erase_package, erase_referrer, export_given, export_owned,
    export_party_rentals, export_received, export_rental_transfers, export_sent, files_of_property,
    files_to_copy, give_up_file, has_files_on_the_way, has_pending_money, hold_original,
    hold_package, is_named, last_copies, list_arriving, list_captured, list_departed,
    list_kept_files, list_only_copies, list_originals_due, list_owned, list_party_rental_files,
    list_party_rentals, list_pending_rentals, list_photos_to_arrive, list_to_copy,
    lock_for_departure, lock_owned, lock_waiting, move_owner, on_the_way, open_account, owns_any,
    package_keys_in_use, package_people, papers_to_arrive, people_to_copy, photo_to_arrive,
    property_outside, rentals_on_the_way, store_package, undo_loss, wait_for_who_left,
    waiting_leave, would_waiting_leave,
};
pub use infra::database::{
    DealCopy, DealReservation, DealUnit, DevelopmentCopy, FloorPlanCopy, HeldCustomer, LeftUnits,
    LinkedUnit, ListedPrice, MemberLock, NamedCustomer, OwnerLock, PropertyOffer, RentalFee,
    RentalFeeKind, ReservedDeals, WantedProperty, deal_copy, developer_names, development_copy,
    hold_development, hold_property, hold_property_owners, leave_units, linked_floor_plans,
    linked_unit, named_properties, overviewed_properties, property_offer, property_owners,
    refuse_own_properties, rental_fees, units_of_deals, wanted_properties,
};
pub use infra::http::{
    ApiDoc, ad_texts_router, developments_router, rental_months_router, router, units_router,
};
// Of the catalogue between brokers, whole: each side is written in its own files.
pub use application::usecases::{catalogue_desk, catalogue_reader};
pub use infra::database::{
    postgres_catalogue_desk_repository, postgres_catalogue_reader_repository,
};
pub use infra::jobs::{clean_up_documents, clean_up_photos, prepare_photos, watch_photo_space};

/// How many properties, for the dashboards. `pool` has the time limit and the connections of who asks.
/// Who asks also checks `PROPERTIES_ENABLED`.
pub fn property_numbers(pool: sqlx::PgPool, is_open_to_agencies: bool) -> PropertyNumbersUseCase {
    let properties = infra::database::PostgresPropertyRepository::new(pool);
    PropertyNumbersUseCase::new(std::sync::Arc::new(properties), is_open_to_agencies)
}

/// The sums of the months of the rentals, for the dashboards. Who asks also checks `PROPERTIES_ENABLED`
/// and `RENTAL_MONTHS_ENABLED`.
pub fn rental_month_numbers(pool: sqlx::PgPool) -> RentalMonthNumbersUseCase {
    use application::usecases::rental_month::sum_account::SumAccountMonthsUseCase;
    let months = infra::database::PostgresRentalMonthRepository::new(pool);
    RentalMonthNumbersUseCase::new(SumAccountMonthsUseCase::new(std::sync::Arc::new(months)))
}

/// The properties of the site of a broker, for the public. `pool` has the time limit and the connections of the site.
/// Who asks also checks that the site is on.
pub fn published_listings(
    pool: sqlx::PgPool,
    storage: std::sync::Arc<dyn shared_kernel::Storage>,
) -> PublishedListings {
    let listings = infra::database::PostgresSiteListingRepository::new(pool);
    PublishedListings::new(std::sync::Arc::new(listings), storage)
}

/// The same properties, for who chooses them in the panel. Who asks also checks that the account may have a site.
pub fn site_listings(context: &PropertiesContext) -> SiteListingUseCases {
    SiteListingUseCases::new(&infra::http::site_listing_desk(context))
}

/// WebP of the photo of a person, without the metadata of the file: one for each width, never larger than the photo.
pub async fn prepare_portrait(
    photo: Vec<u8>,
    widths: Vec<u32>,
) -> Result<Vec<PreparedVersion>, shared_kernel::UseCaseError> {
    use application::usecases::site_listing::prepare_portrait::prepare;
    prepare(move || infra::images::prepare_portrait(photo, &widths)).await
}

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("properties");
    migrator.dangerous_set_table_name("properties._sqlx_migrations");
    migrator.run(pool).await
}

#[cfg(test)]
mod test_support;
