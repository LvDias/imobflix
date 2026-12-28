use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::attempt::Attempt;
use crate::application::repositories::traits::{
    ActivityRepository, ProposalAnswer, TimelineFilter, TimelineItem,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Activity, ActivityContent, ActivityTarget, HistoryChange};
use crate::enterprise::value_objects::ProposalStatus;

#[derive(Default)]
pub struct InMemoryActivityRepository {
    items: Mutex<Vec<TimelineItem>>,
    events: Mutex<Vec<OutboxEvent>>,
    attempts: Mutex<Vec<(Attempt, Uuid)>>,
}

fn is_record(activity: &Activity) -> bool {
    matches!(activity.data().content, ActivityContent::Record { .. })
}

fn is_about(activity: &Activity, target: ActivityTarget) -> bool {
    match (target, &activity.data().content) {
        (ActivityTarget::Deal(id), _) => activity.deal_id() == Some(id),
        (target, ActivityContent::Record { target: of, .. }) => *of == target,
        _ => false,
    }
}

impl InMemoryActivityRepository {
    pub fn with(self, item: TimelineItem) -> Self {
        self.items.lock().unwrap().push(item);
        self
    }

    pub fn activities(&self) -> Vec<Activity> {
        let items = self.items.lock().unwrap();
        items.iter().map(|item| item.activity.clone()).collect()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }

    fn position(&self, activity: &Activity) -> Result<usize, UseCaseError> {
        self.activities()
            .iter()
            .position(|saved| {
                saved.workspace_id() == activity.workspace_id() && saved.id() == activity.id()
            })
            .ok_or(UseCaseError::NotFound("activity"))
    }
}

#[async_trait]
impl ActivityRepository for InMemoryActivityRepository {
    async fn find_record(&self, scope: Scope, id: Uuid) -> Result<Option<Activity>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        Ok(self.activities().into_iter().find(|activity| {
            activity.workspace_id() == workspace_id && activity.id() == id && is_record(activity)
        }))
    }

    async fn timeline(
        &self,
        scope: Scope,
        target: ActivityTarget,
        filter: Option<TimelineFilter>,
        _with_referrals: bool,
        _page: PageRequest,
    ) -> Result<(Vec<TimelineItem>, u64), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let items: Vec<TimelineItem> = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|item| {
                item.activity.workspace_id() == workspace_id && is_about(&item.activity, target)
            })
            .cloned()
            .collect();
        if items.is_empty() {
            return Err(UseCaseError::NotFound("timeline"));
        }
        let items: Vec<TimelineItem> = items
            .into_iter()
            .filter(|item| {
                filter.is_none_or(|filter| match filter {
                    TimelineFilter::Records => is_record(&item.activity),
                    TimelineFilter::History => !is_record(&item.activity),
                    TimelineFilter::Proposals => item.activity.proposal().is_some(),
                })
            })
            .collect();
        let total = items.len() as u64;
        Ok((items, total))
    }

    async fn open_proposals(
        &self,
        scope: Scope,
        _today: Date,
        _page: PageRequest,
    ) -> Result<(Vec<TimelineItem>, u64), UseCaseError> {
        let items = self.items.lock().unwrap();
        let open: Vec<TimelineItem> = items
            .iter()
            .filter(|item| {
                item.activity.workspace_id() == scope.workspace_id()
                    && item
                        .activity
                        .proposal()
                        .is_some_and(|proposal| proposal.status == ProposalStatus::Open)
            })
            .cloned()
            .collect();
        let total = open.len() as u64;
        Ok((open, total))
    }

    async fn registered_by(
        &self,
        scope: Scope,
        attempt: Attempt,
    ) -> Result<Option<Activity>, UseCaseError> {
        let attempts = self.attempts.lock().unwrap().clone();
        for (_, id) in attempts.iter().filter(|(first, _)| *first == attempt) {
            if let Some(activity) = self.find_record(scope, *id).await? {
                return Ok(Some(activity));
            }
        }
        Ok(None)
    }

    async fn insert(
        &self,
        _scope: Scope,
        activity: &Activity,
        attempt: Option<Attempt>,
        event: &OutboxEvent,
    ) -> Result<Activity, UseCaseError> {
        if let Some(attempt) = attempt {
            self.attempts.lock().unwrap().push((attempt, activity.id()));
        }
        self.items.lock().unwrap().push(TimelineItem {
            activity: activity.clone(),
            contact_name: None,
            property_title: None,
        });
        self.events.lock().unwrap().push(event.clone());
        Ok(activity.clone())
    }

    async fn update(
        &self,
        _: Scope,
        _author_member_id: Option<Uuid>,
        before: &Activity,
        after: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let position = self.position(before)?;
        self.items.lock().unwrap()[position].activity = after.clone();
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }

    async fn has_answered(
        &self,
        _: Scope,
        attempt: Attempt,
        proposal_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let attempts = self.attempts.lock().unwrap();
        Ok(self.activities().iter().any(|activity| {
            attempts.contains(&(attempt, activity.id()))
                && matches!(
                    activity.data().content,
                    ActivityContent::History {
                        change: HistoryChange::ProposalAnswered { proposal_id: Some(id), .. },
                        ..
                    } if id == proposal_id
                )
        }))
    }

    async fn answer(
        &self,
        scope: Scope,
        answer: ProposalAnswer<'_>,
        attempt: Option<Attempt>,
        events: &[OutboxEvent],
    ) -> Result<bool, UseCaseError> {
        self.insert(scope, answer.entry, attempt, &events[0])
            .await?;
        let position = self.position(answer.before)?;
        self.items.lock().unwrap()[position].activity = answer.after.clone();
        self.events
            .lock()
            .unwrap()
            .extend(events[1..].iter().cloned());
        Ok(true)
    }

    async fn remove(
        &self,
        _: Scope,
        _author_member_id: Option<Uuid>,
        activity: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let position = self.position(activity)?;
        self.items.lock().unwrap().remove(position);
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
