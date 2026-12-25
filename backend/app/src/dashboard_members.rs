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
            cards: words_of(&dashboard.cards),
            created_at: dashboard.created_at,
            updated_at: dashboard.updated_at,
        });
        Ok(own.collect())
    }
}

/// What the person wrote in each card. A formula names the cards by their titles, as on the screen.
fn words_of(cards: &[StoredCard]) -> Vec<String> {
    let title_of = |card: &StoredCard| {
        let title = match card {
            StoredCard::Known(card) => card.data().title.clone(),
            StoredCard::Unknown { title, .. } => title.clone(),
        };
        title.unwrap_or_else(|| "Cartão sem título".into())
    };
    let titles: HashMap<&str, String> = cards
        .iter()
        .map(|card| {
            let id = match card {
                StoredCard::Known(card) => &card.data().id,
                StoredCard::Unknown { id, .. } => id,
            };
            (id.as_str(), title_of(card))
        })
        .collect();
    let words = |card: &StoredCard| match card {
        StoredCard::Known(known) => match known.formula() {
            Some(formula) => format!("{}: {}", title_of(card), with_titles(formula, &titles)),
            None => title_of(card),
        },
        StoredCard::Unknown { .. } => title_of(card),
    };
    cards.iter().map(words).collect()
}

/// In one pass, so that a title is never read as part of the formula.
fn with_titles(formula: &str, titles: &HashMap<&str, String>) -> String {
    let mut parts = formula.split('{');
    let mut text = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (id, rest) = part.split_once('}').unwrap_or((part, ""));
        let title = titles.get(id).map_or(id, String::as_str);
        text.push_str(&format!("[{title}]{rest}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_names_the_cards_by_their_titles() {
        let titles = HashMap::from([("a", "Receitas {b}".to_string()), ("b", "Gastos".into())]);
        assert_eq!(
            with_titles("={a}-{b}*2", &titles),
            "=[Receitas {b}]-[Gastos]*2"
        );
        assert_eq!(with_titles("=1+1", &titles), "=1+1");
    }
}
