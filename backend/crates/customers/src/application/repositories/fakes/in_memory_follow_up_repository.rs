use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, clock};
use uuid::Uuid;

use crate::application::attempt::Attempt;
use crate::application::repositories::traits::{
    FollowUpAssignee, FollowUpFilter, FollowUpRecord, FollowUpRepository, FollowUpWhen, VisitState,
    Visits,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Activity, FollowUp};

#[derive(Default)]
pub struct InMemoryFollowUpRepository {
    follow_ups: Mutex<Vec<FollowUp>>,
    results: Mutex<Vec<Activity>>,
    events: Mutex<Vec<OutboxEvent>>,
    attempts: Mutex<Vec<(Attempt, Uuid)>>,
}

fn record(follow_up: FollowUp) -> FollowUpRecord {
    FollowUpRecord {
        follow_up,
        contact_name: "Ana Inventada".into(),
        contact_whatsapp: None,
        property_title: None,
        contact_members: Vec::new(),
        contact_has_left: false,
        contact_is_removed: false,
        assignee_is_in_deal: false,
    }
}

fn matches(follow_up: &FollowUp, filter: &FollowUpFilter) -> bool {
    let data = follow_up.data();
    let late = follow_up.is_late(filter.now);
    let next = data.due_on > clock::business_date(filter.now);
    let when = match filter.when {
        None => true,
        Some(FollowUpWhen::Late) => late,
        Some(FollowUpWhen::Today) => !late && !next,
        Some(FollowUpWhen::UntilToday) => !next,
        Some(FollowUpWhen::Next) => next,
    };
    let assignee = match &filter.assignee {
        None => true,
        Some(FollowUpAssignee::User(id)) => data.assignee_id == Some(*id),
        Some(FollowUpAssignee::NobodyOf { active: ids, .. }) => {
            data.assignee_id.is_none_or(|id| !ids.contains(&id))
        }
    };
    let period = match filter.period {
        None => follow_up.completed_at().is_none(),
        Some((from, to)) => (from..=to).contains(&data.due_on),
    };
    when && period
        && assignee
        && filter.contact_id.is_none_or(|id| data.contact_id == id)
        && filter.deal_id.is_none_or(|id| data.deal_id == Some(id))
}

impl InMemoryFollowUpRepository {
    pub fn with(self, follow_up: FollowUp) -> Self {
        self.follow_ups.lock().unwrap().push(follow_up);
        self
    }

    pub fn follow_ups(&self) -> Vec<FollowUp> {
        self.follow_ups.lock().unwrap().clone()
    }

    pub fn results(&self) -> Vec<Activity> {
        self.results.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }

    fn open_position(&self, follow_up: &FollowUp) -> Result<usize, UseCaseError> {
        self.follow_ups()
            .iter()
            .position(|saved| {
                saved.workspace_id() == follow_up.workspace_id()
                    && saved.id() == follow_up.id()
                    && saved.completed_at().is_none()
            })
            .ok_or_else(|| UseCaseError::Conflict("follow_up".into()))
    }
}

#[async_trait]
impl FollowUpRepository for InMemoryFollowUpRepository {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<FollowUpRecord>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        Ok(self
            .follow_ups()
            .into_iter()
            .find(|follow_up| follow_up.workspace_id() == workspace_id && follow_up.id() == id)
            .map(record))
    }

    async fn list(
        &self,
        scope: Scope,
        filter: &FollowUpFilter,
        _page: PageRequest,
    ) -> Result<(Vec<FollowUpRecord>, u64), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let found: Vec<FollowUpRecord> = self
            .follow_ups()
            .into_iter()
            .filter(|follow_up| {
                follow_up.workspace_id() == workspace_id && matches(follow_up, filter)
            })
            .map(record)
            .collect();
        let total = found.len() as u64;
        Ok((found, total))
    }

    /// The state is of the database, whose tests have it.
    async fn list_visits(
        &self,
        scope: Scope,
        property_id: Uuid,
        _state: VisitState,
        _page: PageRequest,
    ) -> Result<Visits, UseCaseError> {
        let mut found = self.follow_ups();
        found.retain(|follow_up| {
            follow_up.workspace_id() == scope.workspace_id()
                && follow_up.data().property_id() == Some(property_id)
        });
        let count = found.len() as u64;
        Ok(Visits {
            records: found.into_iter().map(record).collect(),
            total: count,
            customers: count,
        })
    }

    async fn registered_by(
        &self,
        scope: Scope,
        attempt: Attempt,
    ) -> Result<Option<FollowUpRecord>, UseCaseError> {
        let attempts = self.attempts.lock().unwrap().clone();
        for (_, id) in attempts.iter().filter(|(first, _)| *first == attempt) {
            if let Some(record) = self.find(scope, *id).await? {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    async fn insert(
        &self,
        _scope: Scope,
        _assignee: Option<Scope>,
        follow_up: &FollowUp,
        attempt: Option<Attempt>,
        event: &OutboxEvent,
    ) -> Result<FollowUpRecord, UseCaseError> {
        if let Some(attempt) = attempt {
            self.attempts
                .lock()
                .unwrap()
                .push((attempt, follow_up.id()));
        }
        self.follow_ups.lock().unwrap().push(follow_up.clone());
        self.events.lock().unwrap().push(event.clone());
        Ok(record(follow_up.clone()))
    }

    async fn update(
        &self,
        _scope: Scope,
        _assignee: Option<Scope>,
        before: &FollowUp,
        after: &FollowUp,
        _is_compared: bool,
        event: &OutboxEvent,
    ) -> Result<FollowUpRecord, UseCaseError> {
        let position = self.open_position(before)?;
        self.follow_ups.lock().unwrap()[position] = after.clone();
        self.events.lock().unwrap().push(event.clone());
        Ok(record(after.clone()))
    }

    async fn complete(
        &self,
        _scope: Scope,
        completed: &FollowUp,
        result: Option<&Activity>,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError> {
        let position = self.open_position(completed)?;
        self.follow_ups.lock().unwrap()[position] = completed.clone();
        self.results.lock().unwrap().extend(result.cloned());
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(())
    }

    async fn remove(
        &self,
        _: Scope,
        follow_up: &FollowUp,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let position = self.open_position(follow_up)?;
        self.follow_ups.lock().unwrap().remove(position);
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
