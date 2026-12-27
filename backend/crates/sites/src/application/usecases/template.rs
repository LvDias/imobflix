use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use crate::application::audit::{TemplateStep, template_changed};
use crate::application::door::PanelDoor;
use crate::application::ports::SiteListings;
use crate::application::repositories::traits::{TemplateRepository, changed_meanwhile};
use crate::enterprise::entities::Template;
use crate::enterprise::value_objects::{Accent, Look, Picture};

pub struct SaveTemplateRequest {
    pub name: String,
    pub look: Look,
    pub accent: Accent,
}

/// "Seus modelos". No site changes here: the one that uses a template has its own copy.
pub struct MyTemplatesUseCase {
    door: PanelDoor,
    templates: Arc<dyn TemplateRepository>,
    listings: Arc<dyn SiteListings>,
}

impl MyTemplatesUseCase {
    pub fn new(
        door: PanelDoor,
        templates: Arc<dyn TemplateRepository>,
        listings: Arc<dyn SiteListings>,
    ) -> Self {
        Self {
            door,
            templates,
            listings,
        }
    }

    pub async fn create(
        &self,
        actor: &Actor,
        request: SaveTemplateRequest,
    ) -> Result<Template, UseCaseError> {
        self.door.open(actor).await?;
        let SaveTemplateRequest { name, look, accent } = request;
        self.require_photos_of_the_site(actor, &look, &[]).await?;
        let content = (look, accent);
        let template = Template::new(actor.workspace_id(), &name, content, clock::now())?;
        let event = template_changed(actor, TemplateStep::Created(&template))?;
        self.templates.create(&template, &event).await?;
        Ok(template)
    }

    pub async fn update(
        &self,
        actor: &Actor,
        (id, version): (Uuid, i64),
        request: SaveTemplateRequest,
    ) -> Result<Template, UseCaseError> {
        self.door.open(actor).await?;
        let before = self.find(actor, id).await?;
        before.require_version(version)?;
        let SaveTemplateRequest { name, look, accent } = request;
        // One that it already has may be out only for now, as with an authorization that ended.
        let kept = before.look.photo_keys();
        self.require_photos_of_the_site(actor, &look, &kept).await?;
        let content = (look, accent);
        let after = before.clone().changed(&name, content, clock::now())?;
        if after.has_same_content(&before) {
            return Ok(before);
        }
        let step = TemplateStep::Changed {
            before: &before,
            after: &after,
        };
        let event = template_changed(actor, step)?;
        self.templates.update(&after, &event).await?;
        Ok(after)
    }

    pub async fn delete(&self, actor: &Actor, id: Uuid, version: i64) -> Result<(), UseCaseError> {
        self.door.open(actor).await?;
        let account = actor.workspace_id();
        match self.templates.version_of(account, id).await? {
            None => return Err(UseCaseError::NotFound("site_template")),
            Some(stored) if stored != version => return Err(changed_meanwhile()),
            Some(_) => {}
        }
        let event = template_changed(actor, TemplateStep::Deleted(id))?;
        self.templates.delete(account, (id, version), &event).await
    }

    async fn find(&self, actor: &Actor, id: Uuid) -> Result<Template, UseCaseError> {
        own_template(self.templates.as_ref(), actor, id).await
    }

    /// The same answer for one that left, of another account or that never existed.
    async fn require_photos_of_the_site(
        &self,
        actor: &Actor,
        look: &Look,
        kept: &[Uuid],
    ) -> Result<(), UseCaseError> {
        let mut keys = look.photo_keys();
        keys.retain(|key| !kept.contains(key));
        if keys.is_empty() {
            return Ok(());
        }
        let photos = self.listings.keyed_photos(actor.workspace_id(), &keys);
        let photos = photos.await?;
        for (field, picture) in [
            ("opening_picture", look.opening.picture),
            ("contact_picture", look.contact_page.picture),
        ] {
            let Some(Picture::Photo { key }) = picture else {
                continue;
            };
            if !keys.contains(&key) {
                continue;
            }
            let mut shown = photos.iter().filter(|photo| photo.shown.is_some());
            if !shown.any(|photo| photo.public_key == key) {
                return Err(UseCaseError::validation(
                    field,
                    "Esta foto saiu do site. Escolha outra.",
                ));
            }
        }
        Ok(())
    }
}

pub async fn own_template(
    templates: &dyn TemplateRepository,
    actor: &Actor,
    id: Uuid,
) -> Result<Template, UseCaseError> {
    let found = templates.find(actor.workspace_id(), id).await?;
    found.ok_or(UseCaseError::NotFound("site_template"))
}
