mod account_balance;
mod asset;
mod book;
mod budget;
mod card_debt;
mod catalog;
mod charge;
mod commission;
mod confirmed_import;
pub mod dto;
mod entry;
pub mod entry_dto;
mod invoice;
mod loan;
mod position;
#[cfg(test)]
mod position_tests;
mod reconciliation;
mod rental_fee;
mod report;
mod reserve;
mod statement_import;
#[cfg(test)]
mod tests;
mod transfer;

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::{Actor, UseCaseError};
use utoipa::OpenApi;

use crate::application::book_access::ACCESS_PERMISSION;
use crate::application::ports::RentalFeeDirectory;
use crate::context::FinanceContext;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        let mut doc = book::ApiDoc::openapi();
        doc.merge(account_balance::ApiDoc::openapi());
        doc.merge(budget::ApiDoc::openapi());
        doc.merge(catalog::ApiDoc::openapi());
        doc.merge(charge::ApiDoc::openapi());
        doc.merge(commission::ApiDoc::openapi());
        doc.merge(confirmed_import::ApiDoc::openapi());
        doc.merge(entry::ApiDoc::openapi());
        doc.merge(invoice::ApiDoc::openapi());
        doc.merge(asset::ApiDoc::openapi());
        doc.merge(card_debt::ApiDoc::openapi());
        doc.merge(loan::ApiDoc::openapi());
        doc.merge(rental_fee::ApiDoc::openapi());
        doc.merge(report::ApiDoc::openapi());
        doc.merge(reserve::ApiDoc::openapi());
        doc.merge(reconciliation::ApiDoc::openapi());
        doc.merge(statement_import::ApiDoc::openapi());
        doc.merge(transfer::ApiDoc::openapi());
        doc
    }
}

pub fn router(context: FinanceContext) -> Router {
    guarded(
        Router::new()
            .merge(book::router(&context))
            .merge(account_balance::router(&context))
            .merge(budget::router(&context))
            .merge(catalog::router(&context))
            .merge(charge::router(&context))
            .merge(commission::router(&context))
            .merge(confirmed_import::router(&context))
            .merge(entry::router(&context))
            .merge(invoice::router(&context))
            .merge(asset::router(&context))
            .merge(card_debt::router(&context))
            .merge(loan::router(&context))
            .merge(report::router(&context))
            .merge(reserve::router(&context))
            .merge(reconciliation::router(&context))
            .merge(statement_import::router(&context))
            .merge(transfer::router(&context)),
    )
}

/// Apart from the other routes, because `RENTAL_FEES_ENABLED` turns it on alone.
pub fn rental_fees_router(
    context: &FinanceContext,
    rentals: Arc<dyn RentalFeeDirectory>,
) -> Router {
    guarded(rental_fee::router(context, rentals))
}

fn guarded(areas: Router) -> Router {
    areas.layer(middleware::from_fn(require_finance_access))
}

async fn require_finance_access(
    actor: Actor,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    actor.require(ACCESS_PERMISSION)?;
    Ok(next.run(request).await)
}

#[cfg(test)]
mod guard_tests {
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::routing::get;
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::test_support::actor;

    async fn status(actor: Option<Actor>) -> StatusCode {
        let router = guarded(Router::new().route("/finance/probe", get(async || "ok")));
        let mut request = Request::get("/finance/probe").body(Body::empty()).unwrap();
        if let Some(actor) = actor {
            request.extensions_mut().insert(actor);
        }
        router.oneshot(request).await.unwrap().status()
    }

    #[tokio::test]
    async fn no_finance_route_answers_without_finance_access() {
        let workspace_id = Uuid::now_v7();
        assert_eq!(status(None).await, StatusCode::UNAUTHORIZED);
        for (permissions, expected) in [
            (vec![], StatusCode::FORBIDDEN),
            (vec!["audit:read", "finance:manage"], StatusCode::FORBIDDEN),
            (vec!["finance:access"], StatusCode::OK),
        ] {
            let actor = actor(workspace_id, &permissions);
            assert_eq!(status(Some(actor)).await, expected);
        }
    }
}
