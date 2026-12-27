use async_trait::async_trait;
use auth::{AccountDay, DayAgenda};
use customers::{DueToday, MemberDirectory, due_today};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::members::AuthMemberDirectory;

pub struct AgendaOfCustomers(pub PgPool);

#[async_trait]
impl DayAgenda for AgendaOfCustomers {
    async fn of(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<AccountDay>, UseCaseError> {
        let members = AuthMemberDirectory::new(self.0.clone());
        let mut days = Vec::new();
        for account in members.live_accounts_of(user_id).await? {
            let due = due_today(&self.0, &account.actor, now).await?;
            let (visits, follow_ups): (Vec<DueToday>, Vec<DueToday>) =
                due.into_iter().partition(|due| due.is_visit);
            let hours = |due: Vec<DueToday>| due.into_iter().map(|due| due.due_time).collect();
            days.push(AccountDay {
                workspace_id: account.actor.workspace_id(),
                name: account.name,
                visits: hours(visits),
                follow_ups: hours(follow_ups),
            });
        }
        Ok(days)
    }
}
