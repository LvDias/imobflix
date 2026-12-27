use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::{FollowUpView, active};
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{
    FollowUpAssignee, FollowUpFilter, FollowUpRepository, FollowUpWhen,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhoseFollowUps {
    Mine,
    Nobody,
    Member(Uuid),
}

pub struct ListFollowUpsRequest {
    pub when: Option<FollowUpWhen>,
    pub period: Option<(Date, Date)>,
    pub whose: Option<WhoseFollowUps>,
    pub contact_id: Option<Uuid>,
    pub deal_id: Option<Uuid>,
    pub page: PageRequest,
}

pub struct ListFollowUpsResponse {
    pub data: Vec<FollowUpView>,
    pub meta: PageMeta,
}

pub struct ListFollowUpsUseCase {
    follow_up_repository: Arc<dyn FollowUpRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl ListFollowUpsUseCase {
    pub fn new(
        follow_up_repository: Arc<dyn FollowUpRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            follow_up_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListFollowUpsRequest,
    ) -> Result<ListFollowUpsResponse, UseCaseError> {
        actor.require("customer:read")?;
        if request.whose == Some(WhoseFollowUps::Nobody) {
            actor.require("customer:manage")?;
        }

        let members = self.members.list(actor.workspace_id()).await?;
        let assignee = match request.whose {
            None => None,
            Some(WhoseFollowUps::Mine) => Some(FollowUpAssignee::User(actor.user_id())),
            Some(WhoseFollowUps::Nobody) => Some(FollowUpAssignee::NobodyOf {
                active: active(&members).map(|member| member.user_id).collect(),
                restricted: active(&members)
                    .filter(|member| member.is_in_agency && !member.sees_all_customers)
                    .map(|member| (member.user_id, member.id))
                    .collect(),
            }),
            Some(WhoseFollowUps::Member(id)) => {
                match active(&members).find(|member| member.id == id) {
                    Some(member) => Some(FollowUpAssignee::User(member.user_id)),
                    None => {
                        return Ok(ListFollowUpsResponse {
                            data: Vec::new(),
                            meta: request.page.meta(0),
                        });
                    }
                }
            }
        };
        let filter = FollowUpFilter {
            now: clock::now(),
            when: request.when,
            period: request.period,
            assignee,
            contact_id: request.contact_id,
            deal_id: request.deal_id,
        };
        let (records, total) = self
            .follow_up_repository
            .list(actor.into(), &filter, request.page)
            .await?;

        Ok(ListFollowUpsResponse {
            data: records
                .into_iter()
                .map(|record| FollowUpView::new(actor, record, &members))
                .collect(),
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::Member;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryFollowUpRepository;
    use crate::application::usecases::follow_up::tests::{follow_up, person};
    use crate::test_support::actor;

    #[tokio::test]
    async fn what_was_left_by_who_is_gone_appears_as_nobodys_to_managers_only() {
        let workspace_id = Uuid::now_v7();
        let manager = actor(workspace_id, &["customer:read", "customer:manage"]);
        let me = Member {
            user_id: manager.user_id(),
            ..person("Ana Inventada", true)
        };
        let [colleague, left] = [
            person("Bia Inventada", true),
            person("Caio Inventado", false),
        ];
        let mut follow_ups = InMemoryFollowUpRepository::default();
        let mut members = InMemoryMemberDirectory::default();
        for member in [&me, &colleague, &left] {
            follow_ups = follow_ups.with(follow_up(workspace_id, member));
            members = members.with(workspace_id, member.clone());
        }
        let use_case = ListFollowUpsUseCase::new(Arc::new(follow_ups), Arc::new(members));
        let list = async |actor: &Actor, whose| {
            let request = ListFollowUpsRequest {
                when: None,
                period: None,
                whose,
                contact_id: None,
                deal_id: None,
                page: PageRequest::default(),
            };
            let response = use_case.handle(actor, request).await?;
            let names: Vec<Option<String>> = response
                .data
                .into_iter()
                .map(|view| view.assignee.map(|member| member.name))
                .collect();
            Ok::<_, UseCaseError>(names)
        };

        let [ana, bia] = [&me, &colleague].map(|member| Some(member.name.clone()));
        for (whose, expected) in [
            (None, vec![ana.clone(), bia.clone(), None]),
            (Some(WhoseFollowUps::Mine), vec![ana]),
            (Some(WhoseFollowUps::Member(colleague.id)), vec![bia]),
            (Some(WhoseFollowUps::Member(left.id)), vec![]),
            (Some(WhoseFollowUps::Nobody), vec![None]),
        ] {
            assert_eq!(list(&manager, whose).await.unwrap(), expected, "{whose:?}");
        }

        let broker = actor(workspace_id, &["customer:read"]);
        let nobody = list(&broker, Some(WhoseFollowUps::Nobody)).await;
        assert!(matches!(nobody, Err(UseCaseError::Forbidden)));
        let finance = actor(workspace_id, &["finance:access"]);
        assert!(matches!(
            list(&finance, None).await,
            Err(UseCaseError::Forbidden)
        ));
        let stranger = actor(Uuid::now_v7(), &["customer:read"]);
        assert!(list(&stranger, None).await.unwrap().is_empty());
    }
}
