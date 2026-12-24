mod application;
mod context;
mod enterprise;
mod infra;

pub use application::ports::{
    ErasureEmail, Limit, Limits, Member, MemberDirectory, OwnerNoticeEmail, OwnerNoticeMailer,
    PasswordCheck, PropertyDirectory, RegisteredProperty, SiteFormLimits, WaitingEmail,
    WaitingMailer,
};
pub use application::repositories::traits::{
    ErasedProperties, Exported, ExportedProperty, OwnedProperty,
};
pub use application::usecases::contact::reveal::REVEALS_PER_PERSON;
pub use application::usecases::owner_notice::send_emails::SendOwnerNoticeEmailsUseCase;
pub use context::CustomersContext;
pub use enterprise::value_objects::PropertyUse;
pub use infra::database::departure::{Leaving, depart, hold_for_departure};
pub use infra::database::{
    AccountManagers, LastAnonymized, NamedContact, NamedDeal, OwnedProperties, PropertyLock,
    RecordIds, RecordLock, contact_names, deal_names, hold_contacts, lock_records, needs_answer_of,
    records_seen,
};
pub use infra::http::{ApiDoc, router};
pub use infra::jobs::{
    apply_erasures, clean_up, departure_arrivals, departure_copies, departure_holds,
    departure_leftovers, departure_notices, departure_waits, erasure_emails, erasures,
    owner_notice_emails, send_owner_notices,
};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("customers");
    migrator.dangerous_set_table_name("customers._sqlx_migrations");
    migrator.run(pool).await
}

#[cfg(test)]
mod test_support;
