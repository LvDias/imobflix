use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    MAX_TEMPLATES, TemplateRepository, UnreadableTemplate, changed_meanwhile, full, name_taken,
};
use crate::enterprise::entities::Template;

#[derive(Default)]
struct Stored {
    templates: Vec<Template>,
    unreadable: Vec<(Uuid, UnreadableTemplate)>,
    events: Vec<OutboxEvent>,
}

#[derive(Default)]
pub struct InMemoryTemplateRepository(Mutex<Stored>);

impl InMemoryTemplateRepository {
    pub fn all(&self) -> Vec<Template> {
        self.0.lock().unwrap().templates.clone()
    }

    pub fn put_unreadable(&self, workspace_id: Uuid, template: UnreadableTemplate) {
        let mut stored = self.0.lock().unwrap();
        stored.unreadable.push((workspace_id, template));
    }

    pub fn take_events(&self) -> Vec<OutboxEvent> {
        std::mem::take(&mut self.0.lock().unwrap().events)
    }
}

impl Stored {
    fn require_free_name(&self, template: &Template) -> Result<(), UseCaseError> {
        let name = template.name.to_lowercase();
        let is_same = |one: &Template| {
            one.workspace_id == template.workspace_id
                && one.id != template.id
                && one.name.to_lowercase() == name
        };
        match self.templates.iter().any(is_same) {
            true => Err(name_taken()),
            false => Ok(()),
        }
    }

    fn place(&self, template: &Template, version: i64) -> Result<usize, UseCaseError> {
        let is_it = |one: &Template| {
            (one.id, one.workspace_id, one.version) == (template.id, template.workspace_id, version)
        };
        let place = self.templates.iter().position(is_it);
        place.ok_or_else(changed_meanwhile)
    }
}

#[async_trait]
impl TemplateRepository for InMemoryTemplateRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Template>, UseCaseError> {
        let mut own = self.all();
        own.retain(|one| one.workspace_id == workspace_id);
        own.sort_by_key(|one| one.name.to_lowercase());
        Ok(own)
    }

    async fn unreadable(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<UnreadableTemplate>, UseCaseError> {
        let stored = self.0.lock().unwrap();
        let own = stored.unreadable.iter();
        let own = own.filter(|(account, _)| *account == workspace_id);
        Ok(own.map(|(_, one)| one.clone()).collect())
    }

    async fn version_of(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<i64>, UseCaseError> {
        let read = self.find(workspace_id, id).await?.map(|one| one.version);
        let unread = self.unreadable(workspace_id).await?;
        let unread = unread.into_iter().find(|one| one.id == id);
        Ok(read.or(unread.map(|one| one.version)))
    }

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Template>, UseCaseError> {
        let mut own = self.list(workspace_id).await?.into_iter();
        Ok(own.find(|one| one.id == id))
    }

    async fn create(&self, template: &Template, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let own = self.list(template.workspace_id).await?.len();
        if i64::try_from(own).unwrap() >= MAX_TEMPLATES {
            return Err(full());
        }
        let mut stored = self.0.lock().unwrap();
        stored.require_free_name(template)?;
        stored.templates.push(template.clone());
        stored.events.push(event.clone());
        Ok(())
    }

    async fn update(&self, template: &Template, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut stored = self.0.lock().unwrap();
        let place = stored.place(template, template.version - 1)?;
        stored.require_free_name(template)?;
        stored.templates[place] = template.clone();
        stored.events.push(event.clone());
        Ok(())
    }

    async fn delete(
        &self,
        workspace_id: Uuid,
        (id, version): (Uuid, i64),
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        if self.version_of(workspace_id, id).await? != Some(version) {
            return Err(changed_meanwhile());
        }
        let mut stored = self.0.lock().unwrap();
        stored.templates.retain(|one| one.id != id);
        stored.unreadable.retain(|(_, one)| one.id != id);
        stored.events.push(event.clone());
        Ok(())
    }
}
