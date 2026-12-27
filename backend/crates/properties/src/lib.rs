mod application;
mod context;
mod enterprise;
mod infra;

pub use application::people::Entering;
pub use application::ports::{
    Disk, DiskSpace, FollowedDeal, FollowedDeals, Member, MemberDirectory, OwnerContact,
    OwnerDirectory, PhotoSpace, RevealLimit, SpaceAlert, SpaceWarning, UnseenPerson,
};
pub use application::usecases::property::numbers::{
    Counted, PropertyMeasure, PropertyNumbers, PropertyNumbersUseCase,
};
pub use application::usecases::rental_month::numbers::RentalMonthNumbersUseCase;
pub use application::usecases::rental_month::sum_account::SumAccountMonthsResponse;
pub use context::PropertiesContext;
pub use enterprise::entities::{DealStanding, MonthSums, RentalMonth};
pub use enterprise::value_objects::{BuildingUse, Category, FollowedStage};
pub use infra::database::ownership::{
    AllAuthorizationsGiven, ArrivedFiles, ArrivingFile, ArrivingPhoto, ArrivingProperty,
    AuthorizationsGiven, CaptorLeaving, CapturedProperty, CopiedPropertyFile, DepartedProperty,
    ErasedProperties, FilesOfProperty, GivenAuthorization, KeptFile, KeptOriginals, KeptPhotos,
    LandlordMonth, LandlordTerms, OwnedDocument, OwnedPhoto, OwnedProperty, OwnedPropertyData,
    PartyAdjustment, PartyMonth, PartyRental, PartyRentalData, PartyRentalFile, PendingRental,
    PersonOnTheWay, PropertyArrival, PropertyFile, PropertyFileOutside, PropertyLoss,
    PropertyOutside, PropertyPackage, PropertyToCopy, RentalLink, RentalTransfer, RentalsOnTheWay,
    SentRentalFile, StoredPropertyFile, TenantMonth, TenantReceipt, accept_losses, arrive_photo,
    arrive_property, captor_leaves, captors_naming, count_given, count_kept_originals,
    count_kept_photos, erase_from_packages, erase_original, erase_owner, erase_package,
    export_given, export_owned, export_party_rentals, export_rental_transfers, files_of_property,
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
    LinkedUnit, ListedPrice, MemberLock, NamedCustomer, OwnerLock, ReservedDeals, deal_copy,
    developer_names, development_copy, hold_development, hold_property, hold_property_owners,
    leave_units, linked_floor_plans, linked_unit, named_properties, overviewed_properties,
    property_owners, refuse_own_properties, units_of_deals,
};
pub use infra::http::{ApiDoc, developments_router, rental_months_router, router, units_router};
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

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("properties");
    migrator.dangerous_set_table_name("properties._sqlx_migrations");
    migrator.run(pool).await
}

#[cfg(test)]
mod test_support;
