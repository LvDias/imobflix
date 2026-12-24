use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{Limit, Limits, Member, MemberDirectory, PasswordCheck};

pub const PASSWORD: &str = "senha inventada";

pub struct FakePasswordCheck;

#[async_trait]
impl PasswordCheck for FakePasswordCheck {
    async fn check(&self, _: Uuid, password: &str, _: &str) -> Result<(), UseCaseError> {
        if password == PASSWORD {
            Ok(())
        } else {
            Err(UseCaseError::validation(
                "current_password",
                "Senha incorreta.",
            ))
        }
    }
}

#[derive(Default)]
pub struct InMemoryLimits {
    hits: Mutex<Vec<(&'static str, String)>>,
}

#[async_trait]
impl Limits for InMemoryLimits {
    async fn reserve(&self, limits: &[(Limit, &str)]) -> Result<(), UseCaseError> {
        let mut hits = self.hits.lock().unwrap();
        for (limit, subject) in limits {
            let used = hits
                .iter()
                .filter(|(scope, by)| *scope == limit.scope && by == subject)
                .count();
            if used >= limit.max {
                return Err(UseCaseError::RateLimited {
                    retry_after: limit.window,
                });
            }
        }
        hits.extend(
            limits
                .iter()
                .map(|(limit, subject)| (limit.scope, subject.to_string())),
        );
        Ok(())
    }
}

#[derive(Default)]
pub struct InMemoryMemberDirectory {
    members: Vec<(Uuid, Member)>,
    public_name: Option<String>,
    accounts_read: AtomicUsize,
}

impl InMemoryMemberDirectory {
    pub fn with(mut self, workspace_id: Uuid, member: Member) -> Self {
        self.members.push((workspace_id, member));
        self
    }

    pub fn known_as(name: Option<&str>) -> Self {
        Self {
            public_name: name.map(String::from),
            ..Self::default()
        }
    }

    /// How many times an individual account was asked for.
    pub fn accounts_read(&self) -> usize {
        self.accounts_read.load(Ordering::Relaxed)
    }
}

#[async_trait]
impl MemberDirectory for InMemoryMemberDirectory {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError> {
        Ok(self
            .members
            .iter()
            .filter(|(workspace, _)| *workspace == workspace_id)
            .map(|(_, member)| member.clone())
            .collect())
    }

    async fn public_name(&self, _workspace_id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(self.public_name.clone())
    }

    async fn accepted_hold_days(&self, _: Uuid, _: Uuid) -> Result<Option<i64>, UseCaseError> {
        Ok(Some(90))
    }

    async fn individual_account_of(&self, user_id: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        self.accounts_read.fetch_add(1, Ordering::Relaxed);
        let mut members = self.members.iter();
        let own = members.find(|(_, member)| {
            member.user_id == user_id && member.is_owner && !member.is_in_agency
        });
        Ok(own.map(|(workspace_id, _)| *workspace_id))
    }

    async fn accepted_names(
        &self,
        memberships: &[(Uuid, Uuid)],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let name = |(_, member_id): &(Uuid, Uuid)| (*member_id, "Imobiliária Inventada".to_owned());
        Ok(memberships.iter().map(name).collect())
    }
}

#[tokio::test]
async fn members_of_another_workspace_are_absent() {
    let workspace_id = Uuid::now_v7();
    let ana = Member {
        id: Uuid::now_v7(),
        user_id: Uuid::now_v7(),
        name: "Ana Inventada".into(),
        is_owner: true,
        is_active: true,
        is_in_agency: false,
        sees_all_customers: true,
    };
    let directory = InMemoryMemberDirectory::default().with(workspace_id, ana.clone());

    assert_eq!(directory.list(workspace_id).await.unwrap(), [ana]);
    assert_eq!(directory.list(Uuid::now_v7()).await.unwrap(), []);
}
