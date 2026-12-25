use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use auth::{OwnDashboard, OwnDashboards};
use dashboards::{DashboardMembers, DashboardsContext, StoredCard, dashboards_of};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

pub struct AuthDashboardMembers(pub PgPool);

pub fn context(pool: &PgPool) -> DashboardsContext {
    DashboardsContext {
        pool: pool.clone(),
        members: Arc::new(AuthDashboardMembers(pool.clone())),
    }
}

#[async_trait]
impl DashboardMembers for AuthDashboardMembers {
    async fn find(&self, workspace_id: Uuid, user_id: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        let member = sqlx::query_scalar(
            "SELECT id FROM auth.members \
             WHERE workspace_id = $1 AND user_id = $2 AND deleted_at IS NULL",
        );
        let member = member.bind(workspace_id).bind(user_id);
        Ok(member.fetch_optional(&self.0).await?)
    }

    async fn ended_before(
        &self,
        member_ids: &[Uuid],
        at: OffsetDateTime,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let ended = sqlx::query_scalar(
            "SELECT id FROM auth.members WHERE id = ANY($1) AND deleted_at < $2",
        );
        Ok(ended.bind(member_ids).bind(at).fetch_all(&self.0).await?)
    }
}

/// Also of an account that the person left, while the dashboard exists.
#[async_trait]
impl OwnDashboards for AuthDashboardMembers {
    async fn of(&self, user_id: Uuid) -> Result<Vec<OwnDashboard>, UseCaseError> {
        let accounts: HashMap<Uuid, String> = sqlx::query_as(
            "SELECT m.id, w.name FROM auth.members m \
             JOIN auth.workspaces w ON w.id = m.workspace_id WHERE m.user_id = $1",
        )
        .bind(user_id)
        .fetch_all(&self.0)
        .await?
        .into_iter()
        .collect();
        let member_ids: Vec<Uuid> = accounts.keys().copied().collect();
        let dashboards = dashboards_of(&self.0, &member_ids).await?.into_iter();
        let own = dashboards.map(|dashboard| OwnDashboard {
            account_name: accounts
                .get(&dashboard.owner.member_id)
                .cloned()
                .unwrap_or_default(),
            name: dashboard.name,
            cards: dashboard.cards.iter().map(words_of).collect(),
            created_at: dashboard.created_at,
            updated_at: dashboard.updated_at,
        });
        Ok(own.collect())
    }
}

/// What the person wrote in a card.
fn words_of(card: &StoredCard) -> String {
    let (title, formula) = match card {
        StoredCard::Known(card) => (card.data().title.as_deref(), card.formula()),
        StoredCard::Unknown { title, .. } => (title.as_deref(), None),
    };
    let title = title.unwrap_or("Cartão sem título");
    match formula {
        Some(formula) => format!("{title}: {formula}"),
        None => title.to_string(),
    }
}
