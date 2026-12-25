use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::erasure::lock_deals;
use super::membership;
use super::owned_properties::OwnedProperties;
use super::postgres_erasure_request_repository::{lock_to_answer, member_of, refuse, retain};
use crate::application::ports::AccountPeople;
use crate::application::repositories::traits::{
    ClosingAnswer, ClosingAnswerRepository, ErasureChange, ErasureRequestAudit,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::ErasureStep;

const NOTHING_TO_ANSWER: &str = "Nenhum negócio fechado espera resposta neste pedido.";
const ALREADY_REFUSED: &str = "Este pedido já tem um não.";

/// The people of an account now, read on the connection of who asks.
#[async_trait]
pub trait AccountManagers: Send + Sync {
    /// Nobody of the list loses the role before the transaction ends.
    async fn hold(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError>;

    async fn owns_individual_account(
        &self,
        conn: &mut PgConnection,
        user_id: Uuid,
    ) -> Result<bool, UseCaseError>;
}

pub struct PostgresClosingAnswerRepository {
    pool: PgPool,
    managers: Arc<dyn AccountManagers>,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresClosingAnswerRepository {
    pub fn new(
        pool: PgPool,
        managers: Arc<dyn AccountManagers>,
        properties: Arc<dyn OwnedProperties>,
    ) -> Self {
        Self {
            pool,
            managers,
            properties,
        }
    }
}

#[async_trait]
impl ClosingAnswerRepository for PostgresClosingAnswerRepository {
    async fn answer(
        &self,
        scope: Scope,
        id: Uuid,
        answer: ClosingAnswer,
        people: &AccountPeople,
        now: OffsetDateTime,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let who = member_of(scope)?;
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let row = lock_to_answer(&mut tx, workspace_id, id, who, false).await?;
        // Before the people of the account, as every other write does.
        // Who left with the customer contests nothing any more.
        let is_due = row.has_departed || row.terms().step(now) == ErasureStep::Apply;
        let due_deals = if is_due {
            let deal_ids = lock_deals(&mut tx, workspace_id, row.contact_id).await?;
            let properties = &self.properties;
            properties
                .lock(&mut tx, workspace_id, row.contact_id)
                .await?;
            Some(deal_ids)
        } else {
            None
        };
        let managers = self.managers.hold(&mut tx, workspace_id).await?;
        if !managers.contains(&who.id) {
            return Err(UseCaseError::Forbidden);
        }
        let waiting: Vec<Uuid> = sqlx::query_scalar(
            "SELECT h.closing_id FROM customers.erasure_closings h JOIN customers.deals d \
             ON d.workspace_id = h.workspace_id AND d.id = h.deal_id AND d.closing_id = h.closing_id \
             WHERE h.workspace_id = $1 AND h.request_id = $2 AND h.confirmed_at IS NULL \
             ORDER BY h.closing_id",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        if waiting.is_empty() {
            return refuse(NOTHING_TO_ANSWER);
        }
        let mut seen = answer.seen;
        seen.sort();
        seen.dedup();
        if seen != waiting {
            return Err(UseCaseError::Conflict("erasure_request".into()));
        }
        if answer.keeps {
            sqlx::query(
                "UPDATE customers.erasure_closings SET confirmed_at = $4, confirmed_by_member_id = $5 \
                 WHERE workspace_id = $1 AND request_id = $2 AND closing_id = ANY ($3)",
            )
            .bind(workspace_id)
            .bind(id)
            .bind(&waiting)
            .bind(now)
            .bind(who.id)
            .execute(&mut *tx)
            .await?;
        } else if row.is_refused {
            return refuse(ALREADY_REFUSED);
        }
        sqlx::query(
            "UPDATE customers.erasure_requests SET question_since = NULL, question_told_on = NULL, \
             closing_refused_at = $3, closing_refused_by_member_id = $4 WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .bind((!answer.keeps).then_some(now))
        .bind((!answer.keeps).then_some(who.id))
        .execute(&mut *tx)
        .await?;
        // The routine would only say it within the hour.
        if let Some(deal_ids) = due_deals {
            let properties = self.properties.as_ref();
            let request = (workspace_id, id);
            retain(&mut tx, properties, request, &row, &deal_ids, people, now).await?;
        }
        let change = ErasureChange {
            request_id: id,
            contact_id: row.contact_id,
            target: row.target()?,
        };
        outbox::publish(&mut tx, &audit(change)?).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct TheseManagers(pub Vec<Uuid>);

#[cfg(test)]
#[async_trait]
impl AccountManagers for TheseManagers {
    async fn hold(&self, _: &mut PgConnection, _: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self.0.clone())
    }

    async fn owns_individual_account(
        &self,
        _: &mut PgConnection,
        user_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        Ok(self.0.contains(&user_id))
    }
}
