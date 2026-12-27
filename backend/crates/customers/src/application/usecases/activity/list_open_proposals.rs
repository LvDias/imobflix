use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};

use crate::application::repositories::traits::{ActivityRepository, TimelineItem};

pub struct ListOpenProposalsRequest {
    pub page: PageRequest,
}

pub struct ListOpenProposalsResponse {
    pub data: Vec<TimelineItem>,
    pub meta: PageMeta,
}

pub struct ListOpenProposalsUseCase {
    activity_repository: Arc<dyn ActivityRepository>,
}

impl ListOpenProposalsUseCase {
    pub fn new(activity_repository: Arc<dyn ActivityRepository>) -> Self {
        Self {
            activity_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListOpenProposalsRequest,
    ) -> Result<ListOpenProposalsResponse, UseCaseError> {
        actor.require("customer:read")?;

        let ListOpenProposalsRequest { page } = request;
        let today = clock::business_date(clock::now());
        let (data, total) = self
            .activity_repository
            .open_proposals(actor.into(), today, page)
            .await?;

        Ok(ListOpenProposalsResponse {
            data,
            meta: page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryActivityRepository;
    use crate::enterprise::entities::{
        Activity, ActivityContent, ActivityData, ActivityTarget, Proposal,
    };
    use crate::enterprise::value_objects::{ProposalSide, ProposalStatus, RecordKind};
    use crate::test_support::actor;

    #[tokio::test]
    async fn only_who_reads_customers_sees_the_open_ones_of_the_account() {
        let workspace_id = Uuid::now_v7();
        let mut activities = InMemoryActivityRepository::default();
        for status in [ProposalStatus::Open, ProposalStatus::Refused] {
            let now = clock::now();
            let data = ActivityData {
                author_id: None,
                occurred_at: now,
                content: ActivityContent::Record {
                    target: ActivityTarget::Deal(Uuid::now_v7()),
                    kind: RecordKind::Proposal,
                    text: None,
                    amount_cents: Some(1),
                    proposal: Some(Proposal {
                        made_by: ProposalSide::Buyer,
                        valid_until: None,
                        status,
                        answers_id: None,
                    }),
                },
            };
            activities = activities.with(TimelineItem {
                activity: Activity::new(workspace_id, data, now).unwrap(),
                contact_name: None,
                property_title: None,
            });
        }
        let use_case = ListOpenProposalsUseCase::new(Arc::new(activities));
        let list = async |workspace_id, permission| {
            let page = PageRequest::default();
            let actor = actor(workspace_id, &[permission]);
            use_case
                .handle(&actor, ListOpenProposalsRequest { page })
                .await
        };

        let seen = list(workspace_id, "customer:read").await.unwrap();
        assert_eq!((seen.data.len(), seen.meta.total), (1, 1));
        let other = list(Uuid::now_v7(), "customer:read").await.unwrap();
        assert_eq!(other.meta.total, 0);
        let denied = list(workspace_id, "finance:access").await;
        assert!(matches!(denied, Err(UseCaseError::Forbidden)));
    }
}
