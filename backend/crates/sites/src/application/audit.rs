use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Site, Template};
use crate::enterprise::value_objects::LookOrigin;

const ENTITY: &str = "site";
const TEMPLATE: &str = "site_template";

#[derive(Debug, Clone, Copy)]
pub enum LookStep {
    Used,
    Undone,
}

/// `None` when nothing changed.
pub fn look_changed(
    actor: &Actor,
    before: &Site,
    after: &Site,
    step: LookStep,
) -> Result<Option<OutboxEvent>, UseCaseError> {
    if (&before.look, before.accent) == (&after.look, after.accent) {
        return Ok(None);
    }
    let step = match step {
        LookStep::Used => "used",
        LookStep::Undone => "undone",
    };
    let looks = [&before.look, &after.look].map(|look| look.key());
    let changes = AuditChanges::new()
        .value("look", looks.to_vec())
        .value("look_step", step);
    let changes = match after.look.from {
        LookOrigin::Own { id, .. } => changes.value("template_id", id.to_string()),
        LookOrigin::Ready(_) => changes,
    };
    let changes = with_accent(changes, before, after);
    let entry = AuditEntry::new(actor, action(before), ENTITY, after.id, changes);
    entry.into_event(after.workspace_id).map(Some)
}

#[derive(Debug, Clone, Copy)]
pub enum TemplateStep<'a> {
    Created(&'a Template),
    Changed {
        before: &'a Template,
        after: &'a Template,
    },
    /// Only the id: one that cannot be read is deleted too.
    Deleted(Uuid),
}

/// The name that somebody typed is never in it, only that it changed.
pub fn template_changed(
    actor: &Actor,
    step: TemplateStep<'_>,
) -> Result<OutboxEvent, UseCaseError> {
    let mut changes = AuditChanges::new();
    let (action, id) = match step {
        TemplateStep::Created(template) => (AuditAction::Created, template.id),
        TemplateStep::Deleted(id) => (AuditAction::Deleted, id),
        TemplateStep::Changed { before, after } => {
            if before.name != after.name {
                changes = changes.changed("name");
            }
            if !before.look.is_arranged_as(&after.look) {
                changes = changes.changed("look");
            }
            if before.accent != after.accent {
                let accents = [before.accent, after.accent].map(|accent| accent.as_str());
                changes = changes.value("accent", accents.to_vec());
            }
            (AuditAction::Updated, after.id)
        }
    };
    AuditEntry::new(actor, action, TEMPLATE, id, changes).into_event(actor.workspace_id())
}

fn with_accent(changes: AuditChanges, before: &Site, after: &Site) -> AuditChanges {
    if before.accent == after.accent {
        return changes;
    }
    let accents = [before.accent, after.accent].map(|accent| accent.as_str());
    changes.value("accent", accents.to_vec())
}

fn action(before: &Site) -> AuditAction {
    match before.version {
        0 => AuditAction::Created,
        _ => AuditAction::Updated,
    }
}

/// `None` when nothing changed. The texts, the number and the address are never in it, only that they changed.
pub fn site_changed(
    actor: &Actor,
    before: &Site,
    after: &Site,
) -> Result<Option<OutboxEvent>, UseCaseError> {
    let mut changes = AuditChanges::new();
    for (field, has_changed) in [
        ("headline", before.headline != after.headline),
        ("whatsapp", before.whatsapp != after.whatsapp),
        ("address", before.address != after.address),
        ("portrait", before.portrait != after.portrait),
    ] {
        if has_changed {
            changes = changes.changed(field);
        }
    }
    changes = with_accent(changes, before, after);
    if before.is_on != after.is_on {
        changes = changes.value("is_on", vec![before.is_on, after.is_on]);
    }
    if changes == AuditChanges::new() && before.version > 0 {
        return Ok(None);
    }
    let entry = AuditEntry::new(actor, action(before), ENTITY, after.id, changes);
    entry.into_event(after.workspace_id).map(Some)
}

#[derive(Debug, Clone, Copy)]
pub enum ReadPart {
    MySite,
    Preview,
}

pub fn site_read(actor: &Actor, site: &Site, part: ReadPart) -> Result<OutboxEvent, UseCaseError> {
    let part = match part {
        ReadPart::MySite => "my_site",
        ReadPart::Preview => "preview",
    };
    let changes = AuditChanges::new().value("part", part);
    AuditEntry::new(actor, AuditAction::Consulted, ENTITY, site.id, changes)
        .into_event(site.workspace_id)
}
