pub mod activities;
pub mod contacts;
pub mod deals;
pub mod leads;
mod postgres_contact_repository;
mod postgres_stage_repository;
pub mod stages;

pub use postgres_contact_repository::PostgresContactRepository;
pub use postgres_stage_repository::PostgresStageRepository;

use shared_kernel::UseCaseError;

fn stored<T>(column: &str, value: Option<T>) -> Result<T, UseCaseError> {
    value.ok_or_else(|| UseCaseError::Internal(format!("invalid {column} in the database")))
}
