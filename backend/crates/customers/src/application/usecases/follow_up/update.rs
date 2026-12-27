use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{
    FollowUpFields, FollowUpView, assignee_without_access, changed_elsewhere, require_property,
    scope_of_assignee,
};
use crate::application::audit::follow_up_event;
use crate::application::ports::{MemberDirectory, PropertyDirectory};
use crate::application::repositories::traits::FollowUpRepository;
use crate::enterprise::entities::Visit;

pub struct UpdateFollowUpRequest {
    pub id: Uuid,
    pub fields: FollowUpFields,
    /// What was on the screen when the person started to edit. A page opened before this existed sends none.
    pub seen: Option<FollowUpFields>,
}

pub struct UpdateFollowUpResponse {
    pub data: FollowUpView,
}

pub struct UpdateFollowUpUseCase {
    follow_up_repository: Arc<dyn FollowUpRepository>,
    members: Arc<dyn MemberDirectory>,
    properties: Arc<dyn PropertyDirectory>,
}

impl UpdateFollowUpUseCase {
    pub fn new(
        follow_up_repository: Arc<dyn FollowUpRepository>,
        members: Arc<dyn MemberDirectory>,
        properties: Arc<dyn PropertyDirectory>,
    ) -> Self {
        Self {
            follow_up_repository,
            members,
            properties,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateFollowUpRequest,
    ) -> Result<UpdateFollowUpResponse, UseCaseError> {
        actor.require("customer:write")?;

        let mut record = self
            .follow_up_repository
            .find(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("follow_up"))?;
        let before = &record.follow_up;
        before.require_open()?;
        let members = self.members.list(actor.workspace_id()).await?;
        let (old, chosen) = (before.data(), request.fields.assignee_id);
        let mut data = request.fields.into_data(&members, Some(old.assignee_id))?;
        if data.visit.is_some() && old.visit.is_none() {
            return Err(UseCaseError::validation(
                "visit",
                "Este follow-up não é uma visita. Marque uma visita nova.",
            ));
        }
        if data.visit.is_none() {
            // The place that was typed over is not the one of the property any more.
            let is_same_place = data.action.trim() == old.action;
            data.visit = old.visit.clone().map(|visit| Visit {
                property_id: visit.property_id.filter(|_| is_same_place),
                ..visit
            });
        }
        let after = before.updated(data)?;
        let new = after.data();
        let view = FollowUpView::new(actor, record.clone(), &members);
        let is_compared = request.seen.is_some();
        // The same save sent again finds itself done, and changes nothing.
        if after != *before && request.seen.is_some_and(|seen| !view.is_as(seen)) {
            return Err(changed_elsewhere());
        }
        let is_same_assignment = (old.contact_id, old.deal_id, old.assignee_id)
            == (new.contact_id, new.deal_id, new.assignee_id);
        if chosen.is_some() && is_same_assignment && view.assignee.is_none() {
            return Err(assignee_without_access(new.deal_id));
        }
        if new.property_id() != old.property_id() {
            require_property(&*self.properties, actor, new.property_id()).await?;
        }
        if after != *before {
            let event = follow_up_event(actor, AuditAction::Updated, Some(before), &after)?;
            let assignee = scope_of_assignee(actor, &members, after.data());
            record = self
                .follow_up_repository
                .update(actor.into(), assignee, before, &after, is_compared, &event)
                .await?;
        }

        Ok(UpdateFollowUpResponse {
            data: FollowUpView::new(actor, record, &members),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::clock;

    use super::*;
    use crate::application::ports::fakes::{InMemoryMemberDirectory, InMemoryPropertyDirectory};
    use crate::application::repositories::fakes::InMemoryFollowUpRepository;
    use crate::application::usecases::follow_up::tests::{follow_up, person};
    use crate::test_support::actor;

    #[tokio::test]
    async fn one_left_behind_is_handed_over_and_a_completed_one_is_409() {
        let workspace_id = Uuid::now_v7();
        let [ana, left] = [
            person("Ana Inventada", true),
            person("Bia Inventada", false),
        ];
        let orphan = follow_up(workspace_id, &left);
        let done = follow_up(workspace_id, &ana)
            .completed(clock::now())
            .unwrap();
        let follow_ups = Arc::new(
            InMemoryFollowUpRepository::default()
                .with(orphan.clone())
                .with(done.clone()),
        );
        let members = InMemoryMemberDirectory::default()
            .with(workspace_id, ana.clone())
            .with(workspace_id, left.clone());
        let use_case = UpdateFollowUpUseCase::new(
            follow_ups.clone(),
            Arc::new(members),
            Arc::new(InMemoryPropertyDirectory::default()),
        );
        let hand_to = async |actor: &Actor, id, assignee_id| {
            let data = orphan.data().clone();
            let fields = FollowUpFields {
                contact_id: data.contact_id,
                deal_id: data.deal_id,
                assignee_id: Some(assignee_id),
                action: data.action,
                due_on: data.due_on,
                due_time: data.due_time,
                visit: None,
            };
            let result = use_case
                .handle(
                    actor,
                    UpdateFollowUpRequest {
                        id,
                        fields,
                        seen: None,
                    },
                )
                .await;
            result.map_err(|error| error.status().as_u16())
        };

        let writer = actor(workspace_id, &["customer:write"]);
        let reader = actor(workspace_id, &["customer:read"]);
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        for (who, id, assignee_id, status) in [
            (&writer, orphan.id(), left.id, 422),
            (&writer, done.id(), ana.id, 409),
            (&reader, orphan.id(), ana.id, 403),
            (&stranger, orphan.id(), ana.id, 404),
        ] {
            assert_eq!(hand_to(who, id, assignee_id).await.err(), Some(status));
        }
        assert!(follow_ups.events().is_empty());

        let data = orphan.data().clone();
        let fields = FollowUpFields {
            contact_id: data.contact_id,
            deal_id: data.deal_id,
            assignee_id: None,
            action: "Ligar de novo".into(),
            due_on: data.due_on,
            due_time: data.due_time,
            visit: None,
        };
        let id = orphan.id();
        let request = UpdateFollowUpRequest {
            id,
            fields,
            seen: None,
        };
        let kept = use_case.handle(&writer, request).await.unwrap().data;
        assert_eq!(kept.assignee, None);
        assert_eq!(kept.record.follow_up.data().assignee_id, Some(left.user_id));

        let saved = hand_to(&writer, orphan.id(), ana.id).await.unwrap().data;
        assert_eq!(saved.assignee, Some(ana.clone()));
        hand_to(&writer, orphan.id(), ana.id).await.unwrap();
        assert_eq!(follow_ups.events().len(), 2);
        assert_eq!(
            follow_ups.events()[1].payload["changes"]["assignee_id"],
            json!(ana.user_id)
        );
    }
}
