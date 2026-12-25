use shared_kernel::{OutboxEvent, UseCaseError};
use sqlx::PgPool;

use crate::infra::database::owner_notices::{CaptorTold, tell_captor};

pub struct CaptorToldConsumer {
    pool: PgPool,
}

impl CaptorToldConsumer {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn handle(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let told: CaptorTold = serde_json::from_value(event.payload.clone())
            .map_err(|_| UseCaseError::Internal(format!("invalid {} payload", event.event_type)))?;
        let mut conn = self.pool.acquire().await?;
        tell_captor(&mut conn, event, &told).await
    }
}
