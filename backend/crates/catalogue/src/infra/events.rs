use std::sync::Arc;

use serde::Deserialize;
use shared_kernel::{
    OutboxEvent, PROPERTY_OFFER_ACCESS_ENDED, PROPERTY_OFFER_CLOSED, UseCaseError, clock,
};
use sqlx::PgPool;
use uuid::Uuid;

use super::database::PostgresRequestRepository;
use super::http::door;
use crate::application::repositories::traits::{Ending, RequestRepository};
use crate::application::usecases::routine::EndRequests;
use crate::context::CatalogueContext;
use crate::enterprise::entities::EndCause;

#[derive(Deserialize)]
struct OfferClosed {
    offer_id: Uuid,
}

#[derive(Deserialize)]
struct AccessEnded {
    offer_id: Uuid,
    reader_workspace_id: Uuid,
    epoch: i64,
    cause: String,
}

/// Of `property.offer_closed` and `property.offer_access_ended`. An event delivered twice ends nothing more.
pub struct OfferEndedConsumer {
    requests: PostgresRequestRepository,
}

impl OfferEndedConsumer {
    pub fn new(pool: PgPool) -> Self {
        Self {
            requests: PostgresRequestRepository::new(pool),
        }
    }

    pub async fn handle(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let invalid = || UseCaseError::Internal(format!("invalid {} payload", event.event_type));
        let ending = match event.event_type.as_str() {
            PROPERTY_OFFER_CLOSED => {
                let closed = OfferClosed::deserialize(&event.payload).map_err(|_| invalid())?;
                Ending::Offer(closed.offer_id)
            }
            PROPERTY_OFFER_ACCESS_ENDED => {
                let ended = AccessEnded::deserialize(&event.payload).map_err(|_| invalid())?;
                let cause = match ended.cause.as_str() {
                    "authorization_or_owner" => EndCause::AuthorizationOrOwner,
                    "address" => EndCause::Address,
                    "audience" => EndCause::Audience,
                    "offer_closed" => EndCause::OfferClosed,
                    _ => return Err(invalid()),
                };
                Ending::Reader {
                    offer_id: ended.offer_id,
                    workspace_id: ended.reader_workspace_id,
                    epoch: ended.epoch,
                    cause,
                }
            }
            _ => return Err(invalid()),
        };
        self.requests.end(ending, clock::now()).await.map(|_| ())
    }
}

/// One round of the routine that ends requests: when the API starts, before it answers anything, and every 5 minutes.
pub async fn end_requests(context: &CatalogueContext) -> Result<u64, UseCaseError> {
    // Otherwise who left and came back while it was off would have had all that time, and not 5 minutes.
    let context = context.as_if_on();
    let routine = EndRequests {
        door: door(&context),
        brokers: context.ports.brokers.clone(),
        requests: Arc::new(PostgresRequestRepository::new(context.pool.clone())),
    };
    routine.round().await
}
