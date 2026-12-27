use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use audit::AuditRecordedConsumer;
use billing::WorkspaceCreatedConsumer;
use catalogue::OfferEndedConsumer;
use customers::CaptorToldConsumer;
use finance::{DealConsumer, RentalFeeConsumer};
use futures_util::FutureExt;
use shared_kernel::{
    AUDIT_RECORDED, DEAL_CLOSED, DEAL_REOPENED, OutboxEvent, PROPERTY_CAPTOR_TOLD,
    PROPERTY_OFFER_ACCESS_ENDED, PROPERTY_OFFER_CLOSED, RENTAL_FEE_CHANGED, RENTAL_FEE_RECORDED,
    UseCaseError, WORKSPACE_CREATED, clock, outbox,
};
use sqlx::PgPool;
use time::OffsetDateTime;

use crate::photo_space::OperatorAlert;
use crate::rental_fees::PropertiesRentalFees;

const BATCH_SIZE: i64 = 50;
const IDLE_DELAY: Duration = Duration::from_secs(1);
const WATCH_DELAY: Duration = Duration::from_secs(600);
const STUCK_AFTER: Duration = Duration::from_secs(3_600);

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

#[async_trait]
impl EventConsumer for RentalFeeConsumer {
    async fn consume(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.handle(event).await
    }
}

#[async_trait]
impl EventConsumer for CaptorToldConsumer {
    async fn consume(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.handle(event).await
    }
}

#[async_trait]
impl EventConsumer for OfferEndedConsumer {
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
        let rental_fees = || {
            let rentals = Arc::new(PropertiesRentalFees(pool.clone()));
            RentalFeeConsumer::new(pool.clone(), rentals)
        };
        Self::default()
            .with(AUDIT_RECORDED, AuditRecordedConsumer::new(pool.clone()))
            .with(DEAL_CLOSED, DealConsumer::new(pool.clone()))
            .with(DEAL_REOPENED, DealConsumer::new(pool.clone()))
            .with(PROPERTY_CAPTOR_TOLD, CaptorToldConsumer::new(pool.clone()))
            // Also with the catalogue off: an event that waits holds the erasure of an account.
            .with(PROPERTY_OFFER_CLOSED, OfferEndedConsumer::new(pool.clone()))
            .with(
                PROPERTY_OFFER_ACCESS_ENDED,
                OfferEndedConsumer::new(pool.clone()),
            )
            .with(RENTAL_FEE_CHANGED, rental_fees())
            .with(RENTAL_FEE_RECORDED, rental_fees())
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

/// A task of its own, because `run` may be what stopped. It waits first: what was pending while the server
/// was off is delivered in the meantime.
pub async fn watch(pool: PgPool, event_types: Vec<&'static str>, alert: Arc<OperatorAlert>) {
    loop {
        tokio::time::sleep(WATCH_DELAY).await;
        if let Err(error) = warn_if_stuck(&pool, &event_types, &alert, clock::now()).await {
            tracing::error!(%error, "the outbox was not checked, will run again");
        }
    }
}

pub async fn warn_if_stuck(
    pool: &PgPool,
    event_types: &[&str],
    alert: &OperatorAlert,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let mut conn = pool.acquire().await?;
    let since = now - STUCK_AFTER;
    let (waiting, gave_up) = outbox::count_stuck(&mut conn, event_types, since).await?;
    drop(conn);
    if waiting == 0 && gave_up == 0 {
        return Ok(());
    }
    let text = format!(
        "Eventos esperando há mais de 1 hora: {waiting}.\n\
         Eventos que saíram da fila sem ser entregues: {gave_up}.\n\n\
         Até serem entregues, podem faltar registros na auditoria, comissões de negócios fechados, taxas de \
         aluguel, avisos de mudança em imóveis, o fim de pedidos do catálogo e a assinatura de contas novas.\n\n\
         Procure \"outbox\" no log da API e conserte a causa. Um evento que falha é tentado por cerca \
         de 4 horas e depois sai da fila. O que saiu só volta com o comando de docs/ops/gateways.md, e \
         este aviso se repete todo dia até lá.\n"
    );
    let subject = "A fila de eventos está parada";
    alert
        .send_once_a_day("app.stuck_queue_alerts", subject, text)
        .await
}

pub async fn dispatch_once(pool: &PgPool, consumers: &Consumers) -> Result<usize, UseCaseError> {
    let mut tx = pool.begin().await?;
    let events = outbox::lock_pending(&mut tx, &consumers.event_types(), BATCH_SIZE).await?;
    let mut delivered = 0;
    for event in &events {
        let result = match consumers.by_type.get(event.event_type.as_str()) {
            // A panic is a failure of this event only: it is counted, and the others go on.
            Some(consumer) => AssertUnwindSafe(consumer.consume(event))
                .catch_unwind()
                .await
                .unwrap_or_else(|_| Err(UseCaseError::Internal("the consumer panicked".into()))),
            None => Err(UseCaseError::Internal("event without a consumer".into())),
        };
        match result {
            Ok(()) => {
                outbox::mark_processed(&mut tx, event.id).await?;
                delivered += 1;
            }
            Err(error) => {
                if outbox::mark_failed_attempt(&mut tx, event.id, &error.to_string()).await? {
                    tracing::error!(event_id = %event.id, event_type = %event.event_type, %error, "outbox event gave up after max attempts");
                } else {
                    tracing::warn!(event_id = %event.id, event_type = %event.event_type, %error, "outbox delivery failed, will retry");
                }
            }
        }
    }
    tx.commit().await?;
    Ok(delivered)
}
