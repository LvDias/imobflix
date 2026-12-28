use async_trait::async_trait;
use auth::AppointmentHours;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use time::OffsetDateTime;

pub struct AppointmentsOfCustomers(pub PgPool);

#[async_trait]
impl AppointmentHours for AppointmentsOfCustomers {
    async fn between(
        &self,
        actor: &Actor,
        from: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Vec<OffsetDateTime>, UseCaseError> {
        customers::appointment_hours(&self.0, actor, from, until).await
    }
}
