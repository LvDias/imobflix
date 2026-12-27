pub mod complete;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use shared_kernel::{Actor, UseCaseError};
use time::{Date, Time};
use uuid::Uuid;

use crate::application::ports::{Member, PropertyDirectory};
use crate::application::repositories::traits::FollowUpRecord;
use crate::application::scope::Scope;
use crate::enterprise::entities::{FollowUpData, Visit};

const READ_PROPERTIES: &str = "property:read";

#[derive(PartialEq, Eq)]
pub struct FollowUpFields {
    pub contact_id: Uuid,
    pub deal_id: Option<Uuid>,
    pub assignee_id: Option<Uuid>,
    pub action: String,
    pub due_on: Date,
    pub due_time: Option<Time>,
    /// None in an edit keeps what there is, for a page from before visits existed: only the property goes, when the
    /// place changes.
    pub visit: Option<Visit>,
}

impl FollowUpFields {
    fn into_data(
        self,
        members: &[Member],
        kept: Option<Option<Uuid>>,
    ) -> Result<FollowUpData, UseCaseError> {
        let assignee_id = match self.assignee_id {
            Some(id) => active(members)
                .find(|member| member.id == id)
                .map(|member| Some(member.user_id)),
            None => kept,
        }
        .ok_or_else(|| {
            UseCaseError::validation(
                "assignee_id",
                "Escolha um responsável que faz parte da conta.",
            )
        })?;
        Ok(FollowUpData {
            contact_id: self.contact_id,
            deal_id: self.deal_id,
            assignee_id,
            action: self.action,
            due_on: self.due_on,
            due_time: self.due_time,
            visit: self.visit,
        })
    }
}

pub struct FollowUpView {
    pub record: FollowUpRecord,
    pub assignee: Option<Member>,
    pub has_full_access: Option<bool>,
    pub visit: Option<VisitView>,
}

pub struct VisitView {
    pub visit: Visit,
    /// None also when the property was removed or this person does not see it.
    pub property_code: Option<String>,
}

impl FollowUpView {
    fn new(actor: &Actor, record: FollowUpRecord, members: &[Member]) -> Self {
        let has_full_access = actor.agency_member_id().map(|_| {
            let only = Scope::from(actor).only_member();
            !record.contact_has_left && only.is_none_or(|id| record.contact_members.contains(&id))
        });
        let user_id = record.follow_up.data().assignee_id;
        Self {
            assignee: active(members)
                .find(|member| Some(member.user_id) == user_id && still_attends(member, &record))
                .cloned(),
            has_full_access,
            visit: None,
            record,
        }
    }

    /// As the answer shows it to this person.
    fn fields(&self) -> FollowUpFields {
        let data = self.record.follow_up.data().clone();
        FollowUpFields {
            contact_id: data.contact_id,
            deal_id: data.deal_id,
            assignee_id: self.assignee.as_ref().map(|member| member.id),
            action: data.action,
            due_on: data.due_on,
            due_time: data.due_time,
            visit: data.visit,
        }
    }

    fn is_as(&self, seen: FollowUpFields) -> bool {
        let shown = self.fields();
        let visit = seen.visit.clone().or_else(|| shown.visit.clone());
        shown == FollowUpFields { visit, ..seen }
    }
}

/// Only while visits are turned on: without this, a visit is shown as the follow-up it is.
pub async fn show_visits(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    views: &mut [FollowUpView],
) -> Result<(), UseCaseError> {
    let mut ids: Vec<Uuid> = views
        .iter()
        .filter_map(|view| view.record.follow_up.data().property_id())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let names = if ids.is_empty() || actor.require(READ_PROPERTIES).is_err() {
        Vec::new()
    } else {
        properties.overviewed(actor, &ids).await?
    };
    for view in views {
        let visit = view.record.follow_up.data().visit.clone();
        view.visit = visit.map(|visit| VisitView {
            property_code: names
                .iter()
                .find(|name| Some(name.id) == visit.property_id && !name.is_removed)
                .map(|name| name.code.clone()),
            visit,
        });
    }
    Ok(())
}

async fn require_property(
    properties: &dyn PropertyDirectory,
    actor: &Actor,
    id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let Some(id) = id else { return Ok(()) };
    let found = match actor.require(READ_PROPERTIES) {
        Ok(()) => properties.find(actor, id).await?,
        Err(_) => None,
    };
    match found.filter(|one| !(one.is_removed || one.is_anonymized || one.is_leaving)) {
        Some(_) => Ok(()),
        None => Err(UseCaseError::validation(
            "property_id",
            "Este imóvel não está mais disponível. Escolha outro ou escreva o lugar.",
        )),
    }
}

fn still_attends(member: &Member, record: &FollowUpRecord) -> bool {
    if !member.is_in_agency || member.sees_all_customers {
        return true;
    }
    match record.follow_up.data().deal_id {
        Some(_) => record.assignee_is_in_deal,
        None => record.contact_members.contains(&member.id),
    }
}

pub fn assignee_without_access(deal_id: Option<Uuid>) -> UseCaseError {
    UseCaseError::validation(
        "assignee_id",
        match deal_id {
            Some(_) => "Esta pessoa não é responsável por este negócio. Escolha outra.",
            None => "Esta pessoa não vê este cliente. Escolha outra.",
        },
    )
}

pub fn changed_elsewhere() -> UseCaseError {
    UseCaseError::Refused(
        "Este follow-up mudou em outro lugar. Feche, confira e edite de novo.".into(),
    )
}

fn scope_of_assignee(actor: &Actor, members: &[Member], data: &FollowUpData) -> Option<Scope> {
    actor.agency_member_id()?;
    active(members)
        .find(|member| Some(member.user_id) == data.assignee_id)
        .map(|member| Scope::of_member(actor.workspace_id(), member))
}

fn active(members: &[Member]) -> impl Iterator<Item = &Member> {
    members.iter().filter(|member| member.is_active)
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::enterprise::entities::FollowUp;
    pub use crate::test_support::member as person;

    pub fn fields(assignee_id: Uuid) -> FollowUpFields {
        FollowUpFields {
            contact_id: Uuid::now_v7(),
            deal_id: None,
            assignee_id: Some(assignee_id),
            action: "Texto reservado".into(),
            due_on: date!(2026 - 12 - 22),
            due_time: None,
            visit: None,
        }
    }

    pub fn follow_up(workspace_id: Uuid, assignee: &Member) -> FollowUp {
        let data = fields(assignee.id)
            .into_data(
                &[Member {
                    is_active: true,
                    ..assignee.clone()
                }],
                None,
            )
            .unwrap();
        FollowUp::new(workspace_id, data).unwrap()
    }
}
