mod application;
mod context;
mod enterprise;
mod infra;

pub use application::ports::{
    ErasureEmail, FloorPlanLink, Limit, Limits, ListedPrice, LiveAccount, LossEmail, LostBy,
    Member, MemberDirectory, OwnerNoticeEmail, OwnerNoticeMailer, PasswordCheck, PropertyDirectory,
    PropertyName, PropertyOffer, RegisteredDevelopment, RegisteredFloorPlan, RegisteredProperty,
    RegisteredUnit, RequestEmail, SiteFormLimits, SiteLeadEmail, SiteLeadMailer, StuckBy,
    StuckProperty, WaitingEmail, WaitingMailer,
};
pub use application::queries::{
    Group as NumberGroup, Measure, Numbers, Period, Total as NumberTotal,
};
pub use application::repositories::traits::{
    ArrivedAs, ArrivedPropertyFiles, ArrivingProperty, ArrivingPropertyPhoto, CopyOutside,
    DealReservation, DealUnit, Departed, DepartedProperty, DepartureProperty, ErasedProperties,
    Exported, ExportedAuthorization, ExportedLandlordMonth, ExportedLandlordTerms,
    ExportedMadeReferral, ExportedProperty, ExportedPropertyDocument, ExportedPropertyPhoto,
    ExportedPropertyReferral, ExportedRentAdjustment, ExportedRental, ExportedRentalFile,
    ExportedRentalMonth, ExportedRentalTransfer, ExportedTenantMonth, ExportedTenantReceipt,
    FileOutside, KeptOriginals, KeptPropertyFile, KeptPropertyPhotos, LeftUnits, OwnedProperty,
    PendingRental, PersonRental, PersonRentalFile, PropertiesOnTheWay, PropertiesPreview,
    PropertyAuthorizations, PropertyFile, PropertyFileArriving, PropertyReferral,
    PropertyReferrals, PropertyToCopy, RentalLink, StoredFile,
};
pub use application::repositories::traits::{
    DevelopmentCopied, FilesOfProperty, LostPropertyFileRepository, LostReason, PropertyLoss,
    StoredPropertyFile,
};
pub use application::usecases::broker_form::get::{BrokerFormSettings, GetBrokerFormUseCase};
pub use application::usecases::broker_form::receive::{
    ReceiveBrokerLeadRequest, ReceiveBrokerLeadUseCase,
};
pub use application::usecases::broker_form::save::{SaveBrokerFormRequest, SaveBrokerFormUseCase};
pub use application::usecases::broker_form::send_emails::SendSiteLeadEmailsUseCase;
pub use application::usecases::broker_form::show::{
    ShowBrokerFormRequest, ShowBrokerFormUseCase, ShownBrokerForm,
};
pub use application::usecases::contact::reveal::REVEALS_PER_PERSON;
pub use application::usecases::contact_document::preview::PREVIEWS_PER_PERSON;
pub use application::usecases::contact_document::reveal::OPENINGS_PER_PERSON;
pub use application::usecases::dashboard::CustomerNumbersUseCase;
pub use application::usecases::departure::lost_files::{
    AcceptLoss, AcceptedLoss, CheckedFile, CheckedFiles, FileState, LostFiles, LostFilesUseCase,
};
pub use application::usecases::departure::lost_property_files::{
    AcceptPropertyLoss, CheckedPropertyFile, CheckedPropertyFiles, LostPropertyFilesUseCase,
};
pub use application::usecases::lead_form::receive::{ShownProperty, SiteInterest};
pub use application::usecases::owner_notice::send_emails::SendOwnerNoticeEmailsUseCase;
pub use context::CustomersContext;
pub use enterprise::entities::{PropertySearch, ReferralState};
pub use enterprise::value_objects::{PropertyUse, SearchPurpose, SearchedCategory, SimpleStage};
pub use infra::account_export::{
    CONTACT_COLUMNS, DEAL_COLUMNS, contact_sheet, contacts_left_out, deal_sheet,
    somebody_left_since,
};
pub use infra::broker_form::{BrokerForm, broker_form};
pub use infra::database::departure::{Leaving, depart, hold_for_departure};
pub use infra::database::{
    AccountManagers, DueToday, FollowedDeal, HeldContact, LastAnonymized, NamedContact, NamedDeal,
    NamedInRecord, OwnedProperties, PropertiesLeaving, PropertyArrival, PropertyLock,
    PropertyPackage, RecordIds, RecordLock, RentalsOnTheWay, appointment_hours, contact_names,
    contact_names_in_record, contacts_named, deal_names, due_today, followed_deals, has_open_deal,
    hold_contacts, hold_for_rental, hold_for_write, hold_member_alone, hold_reserved_deal,
    lock_records, needs_answer_of, read_named_in_record, records_seen, seen_deals,
    standing_of_reserved_deals,
};
pub use infra::events::CaptorToldConsumer;
pub use infra::http::{ApiDoc, contract_templates_router, open_proposals_router, router};
pub use infra::jobs::{
    DepartureSwitches, apply_erasures, broker_requests, clean_up, deliver_packages,
    departure_arrivals, departure_copies, departure_holds, departure_leftovers, departure_notices,
    departure_originals, departure_property_arrivals, departure_property_copies,
    departure_requests, departure_routines, departure_waits, erasure_emails, erasures,
    follow_departures, lost_files, old_notices, owner_notice_emails, package_routines,
    send_owner_notices, send_site_leads, site_lead_emails,
};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("customers");
    migrator.dangerous_set_table_name("customers._sqlx_migrations");
    migrator.run(pool).await
}

/// The sums that the dashboards show. `pool` has the time limit and the connections of who asks.
pub fn customer_numbers(pool: sqlx::PgPool) -> CustomerNumbersUseCase {
    let query = infra::database::PostgresNumberQuery::new(pool);
    CustomerNumbersUseCase::new(std::sync::Arc::new(query))
}

#[cfg(test)]
mod test_support;
