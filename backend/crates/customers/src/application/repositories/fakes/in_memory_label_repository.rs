use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    AssignmentAudit, LabelRepository, LabelTarget, LabelUsage,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Label, MAX_LABELS, label_limit_reached, label_name_taken};

#[derive(Default)]
pub struct InMemoryLabelRepository {
    labels: Mutex<Vec<Label>>,
    targets: Mutex<Vec<(Uuid, LabelTarget)>>,
    links: Mutex<Vec<(LabelTarget, Uuid)>>,
    audits: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryLabelRepository {
    pub fn with(self, label: &Label) -> Self {
        self.labels.lock().unwrap().push(label.clone());
        self
    }

    pub fn with_target(self, workspace_id: Uuid, target: LabelTarget) -> Self {
        self.targets.lock().unwrap().push((workspace_id, target));
        self
    }

    pub fn audits(&self) -> Vec<OutboxEvent> {
        self.audits.lock().unwrap().clone()
    }

    fn of(&self, workspace_id: Uuid) -> Vec<Label> {
        let mut labels = self.labels.lock().unwrap().clone();
        labels.retain(|label| label.workspace_id() == workspace_id);
        labels.sort_by_key(|label| (label.name().to_lowercase(), label.id()));
        labels
    }

    fn name_is_free(&self, label: &Label) -> Result<(), UseCaseError> {
        let taken = self.of(label.workspace_id()).iter().any(|other| {
            other.id() != label.id() && other.name().to_lowercase() == label.name().to_lowercase()
        });
        if taken {
            return Err(label_name_taken());
        }
        Ok(())
    }

    fn uses(&self, id: Uuid, contacts: bool) -> u64 {
        let links = self.links.lock().unwrap();
        links
            .iter()
            .filter(|(target, label)| {
                *label == id && matches!(target, LabelTarget::Contact(_)) == contacts
            })
            .count() as u64
    }
}

#[async_trait]
impl LabelRepository for InMemoryLabelRepository {
    async fn list(&self, scope: Scope) -> Result<Vec<LabelUsage>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        Ok(self
            .of(workspace_id)
            .into_iter()
            .map(|label| LabelUsage {
                contacts: self.uses(label.id(), true),
                deals: self.uses(label.id(), false),
                label,
            })
            .collect())
    }

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Label>, UseCaseError> {
        let labels = self.of(workspace_id);
        Ok(labels.into_iter().find(|label| label.id() == id))
    }

    async fn register(
        &self,
        _: Scope,
        label: &Label,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        if self.of(label.workspace_id()).len() >= MAX_LABELS {
            return Err(label_limit_reached());
        }
        self.name_is_free(label)?;
        self.labels.lock().unwrap().push(label.clone());
        self.audits.lock().unwrap().push(audit);
        Ok(())
    }

    async fn update(
        &self,
        _: Scope,
        before: &Label,
        after: &Label,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.name_is_free(after)?;
        let mut labels = self.labels.lock().unwrap();
        let stored = labels
            .iter_mut()
            .find(|label| *label == before)
            .ok_or_else(|| UseCaseError::Conflict("label".into()))?;
        *stored = after.clone();
        self.audits.lock().unwrap().push(audit);
        Ok(())
    }

    async fn remove(&self, scope: Scope, id: Uuid, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        self.labels
            .lock()
            .unwrap()
            .retain(|label| label.workspace_id() != workspace_id || label.id() != id);
        self.links.lock().unwrap().retain(|(_, label)| *label != id);
        self.audits.lock().unwrap().push(audit);
        Ok(())
    }

    async fn list_of(
        &self,
        scope: Scope,
        target: LabelTarget,
    ) -> Result<Option<Vec<Label>>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        if !self
            .targets
            .lock()
            .unwrap()
            .contains(&(workspace_id, target))
        {
            return Ok(None);
        }
        let links = self.links.lock().unwrap();
        let mut labels = self.of(workspace_id);
        labels.retain(|label| links.contains(&(target, label.id())));
        Ok(Some(labels))
    }

    async fn assign(
        &self,
        _scope: Scope,
        target: LabelTarget,
        add: &[Uuid],
        remove: &[Uuid],
        audit: AssignmentAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let mut links = self.links.lock().unwrap();
        links.retain(|(owner, label)| *owner != target || !remove.contains(label));
        links.extend(add.iter().map(|label| (target, *label)));
        self.audits.lock().unwrap().push(audit(add, remove)?);
        Ok(())
    }
}
