use std::sync::Arc;

use rust_decimal::Decimal;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use shared_kernel::{
    DEAL_CLOSED, DEAL_REOPENED, OutboxEvent, RENTAL_FEE_CHANGED, RENTAL_FEE_RECORDED, UseCaseError,
};
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::application::ports::RentalFeeDirectory;
use crate::application::repositories::traits::{DealReopening, RentalFeeSource};
use crate::application::usecases::commission::register::{
    RegisterCommissionRequest, RegisterCommissionUseCase,
};
use crate::application::usecases::commission::reopen::ReopenCommissionUseCase;
use crate::application::usecases::rental_fee::reconcile::{
    ReconcileRentalFeeRequest, ReconcileRentalFeeUseCase,
};
use crate::enterprise::entities::ClosedDeal;
use crate::infra::database::{
    PostgresCommissionRepository, PostgresEntryRepository, PostgresRentalFeeRepository,
};
use crate::infra::http::dto::business_date;

#[derive(Deserialize)]
struct DealClosedPayload {
    deal_id: Uuid,
    closing_id: Uuid,
    #[serde(with = "business_date")]
    closed_on: Date,
    sale_value_cents: i64,
    fee_cents: i64,
    fee_percentage: String,
}

#[derive(Deserialize)]
struct DealReopenedPayload {
    deal_id: Uuid,
    closing_id: Uuid,
}

pub struct DealConsumer {
    register: RegisterCommissionUseCase,
    reopen: ReopenCommissionUseCase,
}

impl DealConsumer {
    pub fn new(pool: PgPool) -> Self {
        let commissions = Arc::new(PostgresCommissionRepository::new(pool.clone()));
        Self {
            register: RegisterCommissionUseCase::new(commissions.clone()),
            reopen: ReopenCommissionUseCase::new(
                Arc::new(PostgresEntryRepository::new(pool)),
                commissions,
            ),
        }
    }

    pub async fn handle(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let workspace_id = event.workspace_id;
        match event.event_type.as_str() {
            DEAL_CLOSED => {
                let payload: DealClosedPayload = read(event)?;
                let fee_percentage =
                    Decimal::from_str_exact(&payload.fee_percentage).map_err(|_| invalid(event))?;
                if payload.fee_cents < 0 || payload.sale_value_cents < payload.fee_cents {
                    return Err(invalid(event));
                }
                let deal = ClosedDeal {
                    deal_id: payload.deal_id,
                    closing_id: payload.closing_id,
                    closed_on: payload.closed_on,
                    sale_value: payload.sale_value_cents,
                    fee: payload.fee_cents,
                    fee_percentage,
                };
                self.register
                    .handle(RegisterCommissionRequest { workspace_id, deal })
                    .await
            }
            DEAL_REOPENED => {
                let payload: DealReopenedPayload = read(event)?;
                self.reopen
                    .handle(DealReopening {
                        workspace_id,
                        deal_id: payload.deal_id,
                        closing_id: payload.closing_id,
                        reopened_at: event.occurred_at,
                    })
                    .await
            }
            _ => Err(UseCaseError::Internal("not a deal event".into())),
        }
    }
}

/// Only ids: what a record is worth is asked of the rentals.
#[derive(Deserialize)]
struct RentalFeePayload {
    record_id: Uuid,
    rental_id: Uuid,
    property_id: Uuid,
}

pub struct RentalFeeConsumer {
    reconcile: ReconcileRentalFeeUseCase,
}

impl RentalFeeConsumer {
    pub fn new(pool: PgPool, rentals: Arc<dyn RentalFeeDirectory>) -> Self {
        let fees = Arc::new(PostgresRentalFeeRepository::new(pool));
        Self {
            reconcile: ReconcileRentalFeeUseCase::new(fees, rentals),
        }
    }

    pub async fn handle(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let is_new = match event.event_type.as_str() {
            RENTAL_FEE_RECORDED => true,
            RENTAL_FEE_CHANGED => false,
            _ => return Err(UseCaseError::Internal("not a rental fee event".into())),
        };
        let payload: RentalFeePayload = read(event)?;
        let source = RentalFeeSource {
            workspace_id: event.workspace_id,
            record_id: payload.record_id,
            rental_id: payload.rental_id,
            property_id: payload.property_id,
        };
        self.reconcile
            .handle(ReconcileRentalFeeRequest { source, is_new })
            .await
    }
}

fn read<T: DeserializeOwned>(event: &OutboxEvent) -> Result<T, UseCaseError> {
    serde_json::from_value(event.payload.clone()).map_err(|_| invalid(event))
}

fn invalid(event: &OutboxEvent) -> UseCaseError {
    UseCaseError::Internal(format!("invalid {} payload", event.event_type))
}
