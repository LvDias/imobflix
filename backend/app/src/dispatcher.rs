use std::time::Duration;

use audit::AuditRecordedConsumer;
use shared_kernel::{AUDIT_RECORDED, UseCaseError, outbox};
use sqlx::PgPool;

const BATCH_SIZE: i64 = 50;
const IDLE_DELAY: Duration = Duration::from_secs(1);

pub async fn run(pool: PgPool, audit: AuditRecordedConsumer) {
    loop {
        match dispatch_once(&pool, &audit).await {
            Ok(0) => tokio::time::sleep(IDLE_DELAY).await,
            Ok(_) => {}
            Err(error) => {
                tracing::error!(error = %error, "outbox dispatch failed");
                tokio::time::sleep(IDLE_DELAY).await;
            }
        }
    }
}

pub async fn dispatch_once(
    pool: &PgPool,
    audit: &AuditRecordedConsumer,
) -> Result<usize, UseCaseError> {
    let mut tx = pool.begin().await?;
    let events = outbox::lock_pending(&mut tx, BATCH_SIZE).await?;
    let mut delivered = 0;
    for event in &events {
        let result = match event.event_type.as_str() {
            AUDIT_RECORDED => audit.handle(event).await.map(|_| ()),
            other => Err(UseCaseError::Internal(format!("no consumer for {other}"))),
        };
        match result {
            Ok(()) => {
                outbox::mark_processed(&mut tx, event.id).await?;
                delivered += 1;
            }
            Err(error) => {
                if outbox::mark_failed_attempt(&mut tx, event.id, &error.to_string()).await? {
                    tracing::error!(event_id = %event.id, event_type = %event.event_type, "outbox event gave up after max attempts");
                } else {
                    tracing::warn!(event_id = %event.id, event_type = %event.event_type, "outbox delivery failed, will retry");
                }
            }
        }
    }
    tx.commit().await?;
    Ok(delivered)
}
