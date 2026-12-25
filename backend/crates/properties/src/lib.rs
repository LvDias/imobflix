mod application;
mod context;
mod enterprise;
mod infra;

pub use application::people::Entering;
pub use application::ports::{
    Disk, DiskSpace, FollowedDeal, FollowedDeals, Member, MemberDirectory, OwnerContact,
    OwnerDirectory, PhotoSpace, RevealLimit, SpaceAlert, SpaceWarning, UnseenPerson,
};
pub use context::PropertiesContext;
pub use enterprise::value_objects::{BuildingUse, FollowedStage};
pub use infra::database::ownership::{
    AllAuthorizationsGiven, AuthorizationsGiven, CaptorLeaving, CapturedProperty,
    CopiedPropertyFile, ErasedProperties, GivenAuthorization, KeptFile, KeptPhotos, LandlordMonth,
    LandlordTerms, OwnedDocument, OwnedPhoto, OwnedProperty, OwnedPropertyData, PartyAdjustment,
    PartyMonth, PartyRental, PartyRentalData, PartyRentalFile, PendingRental, PropertyFile,
    PropertyPackage, PropertyToCopy, RentalLink, RentalTransfer, TenantMonth, TenantReceipt,
    captor_leaves, captors_naming, count_given, count_kept_photos, erase_owner, export_given,
    export_owned, export_party_rentals, export_rental_transfers, files_to_copy, has_pending_money,
    is_in_the_only_copy, is_named, last_copies, list_captured, list_departed, list_kept_files,
    list_owned, list_party_rental_files, list_party_rentals, list_pending_rentals, list_to_copy,
    lock_for_departure, lock_owned, lock_waiting, move_owner, owns_any, package_keys_in_use,
    people_to_copy, store_package, waiting_leave, would_waiting_leave,
};
pub use infra::database::{
    DealCopy, DevelopmentCopy, FloorPlanCopy, HeldCustomer, ListedPrice, MemberLock, NamedCustomer,
    OwnerLock, deal_copy, developer_names, development_copy, hold_development, hold_property,
    hold_property_owners, linked_floor_plans, named_properties, property_owners,
    refuse_own_properties,
};
pub use infra::http::{ApiDoc, developments_router, rental_months_router, router};
pub use infra::jobs::{clean_up_documents, clean_up_photos, prepare_photos, watch_photo_space};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("properties");
    migrator.dangerous_set_table_name("properties._sqlx_migrations");
    migrator.run(pool).await
}

#[cfg(test)]
mod test_support;
