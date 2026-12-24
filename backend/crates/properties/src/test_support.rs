use shared_kernel::{Actor, Channel};
use sqlx::PgPool;
use uuid::Uuid;

use crate::enterprise::entities::PropertyData;
use crate::enterprise::value_objects::{Category, Purpose};

pub fn actor(workspace_id: Uuid, permissions: &[&str]) -> Actor {
    let permissions = permissions.iter().map(|name| name.to_string()).collect();
    Actor::new(Uuid::now_v7(), workspace_id, permissions, Channel::Web)
}

pub fn flat() -> PropertyData {
    PropertyData::new(
        Purpose::Sale,
        Category::Apartment,
        ["GO", "Goiânia", "Setor Bueno"].map(String::from),
    )
}

pub async fn migrated(pool: &PgPool) {
    shared_kernel::migrate(pool).await.unwrap();
    crate::migrate(pool).await.unwrap();
}
