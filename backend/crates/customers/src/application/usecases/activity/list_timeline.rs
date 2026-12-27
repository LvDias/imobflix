use std::sync::Arc;

use shared_kernel::{Actor, Channel, PageMeta, PageRequest, UseCaseError};

use super::{has_answer, require_change};
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{ActivityRepository, TimelineFilter, TimelineItem};
use crate::enterprise::entities::{ActivityContent, ActivityTarget, HistoryChange};

pub struct ListTimelineRequest {
    pub target: ActivityTarget,
    pub filter: Option<TimelineFilter>,
    pub page: PageRequest,
}

pub struct TimelineEntry {
    pub item: TimelineItem,
    pub author: Option<String>,
    pub assignee: Option<String>,
    pub can_edit: bool,
}

pub struct ListTimelineResponse {
    pub data: Vec<TimelineEntry>,
    pub meta: PageMeta,
}

pub struct ListTimelineUseCase {
    activity_repository: Arc<dyn ActivityRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl ListTimelineUseCase {
    pub fn new(
        activity_repository: Arc<dyn ActivityRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            activity_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTimelineRequest,
    ) -> Result<ListTimelineResponse, UseCaseError> {
        actor.require("customer:read")?;

        let ListTimelineRequest {
            target,
            filter,
            page,
        } = request;
        // The chat does not read the referrals.
        let with_referrals = actor.channel() == Channel::Web;
        let (items, total) = self
            .activity_repository
            .timeline(actor.into(), target, filter, with_referrals, page)
            .await?;
        let members = self.members.list(actor.workspace_id()).await?;
        let name = |user_id| {
            members
                .iter()
                .find(|member| Some(member.user_id) == user_id)
                .map(|member| member.name.clone())
        };
        let data = items
            .into_iter()
            .map(|item| {
                let data = item.activity.data();
                let assignee = match data.content {
                    ActivityContent::History {
                        change:
                            HistoryChange::AssigneeAdded { user_id }
                            | HistoryChange::AssigneeRemoved { user_id },
                        ..
                    } => name(Some(user_id)),
                    _ => None,
                };
                TimelineEntry {
                    author: name(data.author_id),
                    assignee,
                    can_edit: matches!(data.content, ActivityContent::Record { .. })
                        && require_change(actor, &item.activity).is_ok()
                        && !has_answer(&item.activity),
                    item,
                }
            })
            .collect();

        Ok(ListTimelineResponse {
            data,
            meta: page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::Member;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryActivityRepository;
    use crate::enterprise::entities::{Activity, ActivityData};
    use crate::enterprise::value_objects::RecordKind;
    use crate::test_support::actor;

    #[tokio::test]
    async fn who_left_keeps_the_name_and_only_own_records_can_be_edited() {
        let workspace_id = Uuid::now_v7();
        let deal_id = Uuid::now_v7();
        let reader = actor(workspace_id, &["customer:read", "customer:write"]);
        let left = Member {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            name: "Bia Inventada".into(),
            is_owner: false,
            is_active: false,
            is_in_agency: false,
            sees_all_customers: true,
        };
        let record = ActivityContent::Record {
            target: ActivityTarget::Deal(deal_id),
            kind: RecordKind::Call,
            text: None,
            amount_cents: None,
            proposal: None,
        };
        let change = ActivityContent::History {
            deal_id: Some(deal_id),
            change: HistoryChange::AssigneeAdded {
                user_id: left.user_id,
            },
        };
        let mut activities = InMemoryActivityRepository::default();
        for (author_id, content) in [
            (Some(reader.user_id()), record.clone()),
            (Some(left.user_id), record),
            (Some(reader.user_id()), change.clone()),
            (None, change),
        ] {
            let now = clock::now();
            let data = ActivityData {
                author_id,
                occurred_at: now,
                content,
            };
            activities = activities.with(TimelineItem {
                activity: Activity::new(workspace_id, data, now).unwrap(),
                contact_name: None,
                property_title: None,
            });
        }
        let use_case = ListTimelineUseCase::new(
            Arc::new(activities),
            Arc::new(InMemoryMemberDirectory::default().with(workspace_id, left)),
        );
        let list = async |actor: &Actor, filter| {
            let request = ListTimelineRequest {
                target: ActivityTarget::Deal(deal_id),
                filter,
                page: PageRequest::default(),
            };
            use_case.handle(actor, request).await
        };

        let entries = list(&reader, None).await.unwrap().data;
        let seen: Vec<_> = entries
            .iter()
            .map(|entry| {
                (
                    entry.author.as_deref(),
                    entry.assignee.as_deref(),
                    entry.can_edit,
                )
            })
            .collect();
        let bia = Some("Bia Inventada");
        assert_eq!(
            seen,
            [
                (None, None, true),
                (bia, None, false),
                (None, bia, false),
                (None, bia, false)
            ]
        );
        for filter in [TimelineFilter::Records, TimelineFilter::History] {
            assert_eq!(list(&reader, Some(filter)).await.unwrap().meta.total, 2);
        }

        let finance = actor(workspace_id, &["finance:access"]);
        let denied = list(&finance, None).await;
        assert!(matches!(denied, Err(UseCaseError::Forbidden)));
        let stranger = actor(Uuid::now_v7(), &["customer:read"]);
        let absent = list(&stranger, None).await;
        assert!(matches!(absent, Err(UseCaseError::NotFound(_))));
    }
}
