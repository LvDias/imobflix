use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub is_owner: bool,
    pub is_active: bool,
    pub is_in_agency: bool,
    pub sees_all_customers: bool,
}

/// An account that a person is in now.
pub struct LiveAccount {
    /// What they may do there.
    pub actor: Actor,
    pub name: String,
}

#[async_trait]
pub trait MemberDirectory: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError>;

    /// Nothing enters a suspended account.
    async fn is_suspended(&self, workspace_id: Uuid) -> Result<bool, UseCaseError>;

    /// By name, and never a suspended one.
    async fn live_accounts_of(&self, user_id: Uuid) -> Result<Vec<LiveAccount>, UseCaseError>;

    async fn public_name(&self, workspace_id: Uuid) -> Result<Option<String>, UseCaseError>;

    /// The days of the rule this person accepted last, not the ones the agency has now.
    async fn accepted_hold_days(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
    ) -> Result<Option<i64>, UseCaseError>;

    /// The individual account this person owns, never one where they are only a member.
    async fn individual_account_of(&self, user_id: Uuid) -> Result<Option<Uuid>, UseCaseError>;

    async fn individual_account_since(
        &self,
        user_id: Uuid,
    ) -> Result<Option<OffsetDateTime>, UseCaseError>;

    /// By member, of pairs of account and member: the name in the rule they accepted last, and not the one
    /// the agency has now, for who left it.
    async fn accepted_names(
        &self,
        memberships: &[(Uuid, Uuid)],
    ) -> Result<HashMap<Uuid, String>, UseCaseError>;
}

/// Who hears about a request to erase, besides its broker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountPeople {
    managers: Vec<Uuid>,
    active: Vec<Uuid>,
}

impl From<Vec<Member>> for AccountPeople {
    fn from(members: Vec<Member>) -> Self {
        let active = || members.iter().filter(|member| member.is_active);
        Self {
            managers: active()
                .filter(|member| member.sees_all_customers)
                .map(|member| member.id)
                .collect(),
            active: active().map(|member| member.id).collect(),
        }
    }
}

impl AccountPeople {
    fn managers_but(&self, broker: Uuid) -> impl Iterator<Item = Uuid> {
        self.managers
            .iter()
            .copied()
            .filter(move |id| *id != broker)
    }

    pub fn can_answer(&self, broker: Uuid) -> bool {
        self.managers_but(broker).next().is_some()
    }

    /// Everybody who can answer, and who asked even when they no longer can.
    pub fn who_answers(&self, broker: Uuid, asked_by: Uuid) -> Vec<Uuid> {
        let asked_by = self.active.iter().copied().find(|id| *id == asked_by);
        let others = self.managers_but(broker).filter(|id| Some(*id) != asked_by);
        others.chain(asked_by).collect()
    }

    /// Who asked, or whoever manages the account when they left it.
    pub fn who_follows(&self, broker: Uuid, asked_by: Uuid) -> Vec<Uuid> {
        if self.active.contains(&asked_by) {
            vec![asked_by]
        } else {
            self.managers_but(broker).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_broker_of_the_request_is_never_asked_and_who_left_is_replaced() {
        let member = |sees_all_customers, is_active| Member {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            name: "Pessoa Inventada".into(),
            is_owner: false,
            is_active,
            is_in_agency: true,
            sees_all_customers,
        };
        let [owner, admin, colleague] =
            [member(true, true), member(true, true), member(false, true)];
        let gone = member(true, false);
        let [broker, asker, demoted, left] = [owner.id, admin.id, colleague.id, gone.id];
        let people = AccountPeople::from(vec![owner, admin, colleague, gone]);

        assert_eq!(people.who_answers(broker, asker), [asker]);
        assert_eq!(people.who_answers(broker, demoted), [asker, demoted]);
        assert_eq!(people.who_answers(broker, left), [asker]);
        assert_eq!(people.who_follows(broker, demoted), [demoted]);
        assert_eq!(people.who_follows(broker, left), [asker]);
        assert!(people.can_answer(broker));
        assert!(!AccountPeople::default().can_answer(broker));
    }
}
