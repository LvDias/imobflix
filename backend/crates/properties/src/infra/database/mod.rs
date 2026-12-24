pub mod ownership;
mod postgres_owner_repository;
mod postgres_property_repository;
mod postgres_registry_number_repository;
mod property_row;

pub use postgres_owner_repository::{OwnerLock, PostgresOwnerRepository};
pub use postgres_property_repository::PostgresPropertyRepository;
pub use postgres_registry_number_repository::PostgresRegistryNumberRepository;
