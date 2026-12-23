use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use audit::AuditRecordedConsumer;
use billing::WorkspaceCreatedConsumer;
use finance::DealConsumer;
use shared_kernel::{
    AUDIT_RECORDED, DEAL_CLOSED, DEAL_REOPENED, OutboxEvent, UseCaseError, WORKSPACE_CREATED,
    outbox,
};
use sqlx::PgPool;

const BATCH_SIZE: i64 = 50;
const IDLE_DELAY: Duration = Duration::from_secs(1);

#[async_trait]
pub trait EventConsumer: Send + Sync {
    async fn consume(&self, event: &OutboxEvent) -> Result<(), UseCaseError>;
}

#[async_trait]
impl EventConsumer for AuditRecordedConsumer {
    async fn consume(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.handle(event).await.map(|_| ())
    }
}

#[async_trait]
impl EventConsumer for WorkspaceCreatedConsumer {
    async fn consume(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.handle(event).await.map(|_| ())
    }
}

#[async_trait]
impl EventConsumer for DealConsumer {
    async fn consume(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.handle(event).await
    }
}

#[derive(Default)]
pub struct Consumers {
    by_type: BTreeMap<&'static str, Box<dyn EventConsumer>>,
}

impl Consumers {
    pub fn new(pool: &PgPool) -> Self {
        Self::default()
            .with(AUDIT_RECORDED, AuditRecordedConsumer::new(pool.clone()))
            .with(DEAL_CLOSED, DealConsumer::new(pool.clone()))
            .with(DEAL_REOPENED, DealConsumer::new(pool.clone()))
            .with(
                WORKSPACE_CREATED,
                WorkspaceCreatedConsumer::new(pool.clone()),
            )
    }

    pub fn with(
        mut self,
        event_type: &'static str,
        consumer: impl EventConsumer + 'static,
    ) -> Self {
        self.by_type.insert(event_type, Box::new(consumer));
        self
    }

    pub fn event_types(&self) -> Vec<&'static str> {
        self.by_type.keys().copied().collect()
    }
}

pub async fn run(pool: PgPool, consumers: Consumers) {
    loop {
        match dispatch_once(&pool, &consumers).await {
            Ok(0) => tokio::time::sleep(IDLE_DELAY).await,
            Ok(_) => {}
            Err(error) => {
                tracing::error!(error = %error, "outbox dispatch failed");
                tokio::time::sleep(IDLE_DELAY).await;
            }
        }
    }
}

pub async fn dispatch_once(pool: &PgPool, consumers: &Consumers) -> Result<usize, UseCaseError> {
    let mut tx = pool.begin().await?;
    let events = outbox::lock_pending(&mut tx, &consumers.event_types(), BATCH_SIZE).await?;
    let mut delivered = 0;
    for event in &events {
        let result = match consumers.by_type.get(event.event_type.as_str()) {
            Some(consumer) => consumer.consume(event).await,
            None => Err(UseCaseError::Internal("event without a consumer".into())),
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
