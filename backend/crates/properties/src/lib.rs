mod application;
mod context;
mod enterprise;
mod infra;

pub use application::ports::{Member, MemberDirectory, OwnerContact, OwnerDirectory, RevealLimit};
pub use context::PropertiesContext;
pub use enterprise::value_objects::BuildingUse;
pub use infra::database::ownership::{
    OwnedProperty, OwnedPropertyData, erase_owner, export_owned, list_owned, move_owner, owns_any,
};
pub use infra::database::{
    DealCopy, OwnerLock, deal_copy, hold_property, hold_property_owners, property_owners,
};
pub use infra::http::{ApiDoc, router};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("properties");
    migrator.dangerous_set_table_name("properties._sqlx_migrations");
    migrator.run(pool).await
}

#[cfg(test)]
mod test_support;
