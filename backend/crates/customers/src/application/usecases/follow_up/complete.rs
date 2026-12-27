use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::{FollowUpFields, FollowUpView, changed_elsewhere};
use crate::application::audit::{activity_event, follow_up_event};
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::FollowUpRepository;
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityData, ActivityTarget, FollowUpData,
};
use crate::enterprise::value_objects::{RecordKind, text};

const VISIT_TEXT: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisitOutcome {
    Happened,
    Missed,
    Cancelled,
}

pub enum FollowUpResult {
    Record {
        kind: RecordKind,
        text: Option<String>,
    },
    Visit {
        outcome: VisitOutcome,
        text: Option<String>,
    },
}

impl FollowUpResult {
    /// Only a visit that happened is one in the timeline: the others are notes that say why there was none.
    fn record(
        self,
        data: &FollowUpData,
        today: Date,
    ) -> Result<(RecordKind, Option<String>), UseCaseError> {
        let (outcome, text) = match self {
            Self::Record { kind, text } => return Ok((kind, text)),
            Self::Visit { outcome, text } => (outcome, text::paragraph("text", text, VISIT_TEXT)?),
        };
        if data.visit.is_none() {
            return Err(UseCaseError::validation(
                "visit_outcome",
                "Este follow-up não é uma visita.",
            ));
        }
        if outcome == VisitOutcome::Happened && data.due_on > today {
            return Err(UseCaseError::validation(
                "visit_outcome",
                "O dia desta visita ainda não chegou. Se ela já aconteceu, corrija a data antes.",
            ));
        }
        let (kind, said) = match outcome {
            VisitOutcome::Happened => (RecordKind::Visit, "Aconteceu"),
            VisitOutcome::Missed => (RecordKind::Note, "Não aconteceu"),
            VisitOutcome::Cancelled => (RecordKind::Note, "Foi cancelada"),
        };
        let day = data.due_on;
        let time = data.due_time.map_or_else(String::new, |time| {
            format!(" às {:02}:{:02}", time.hour(), time.minute())
        });
        let line = format!(
            "{said}. {}, {:02}/{:02}/{}{time}.",
            data.action,
            day.day(),
            u8::from(day.month()),
            day.year()
        );
        let text = text.map_or(line.clone(), |text| format!("{line}\n{text}"));
        Ok((kind, Some(text)))
    }
}

pub struct CompleteFollowUpRequest {
    pub id: Uuid,
    pub result: Option<FollowUpResult>,
    /// As in an edit: who says how a visit went has the day and the place on the screen.
    pub seen: Option<FollowUpFields>,
}

pub struct CompleteFollowUpResponse {
    pub data: FollowUpView,
}

pub struct CompleteFollowUpUseCase {
    follow_up_repository: Arc<dyn FollowUpRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl CompleteFollowUpUseCase {
    pub fn new(
        follow_up_repository: Arc<dyn FollowUpRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            follow_up_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CompleteFollowUpRequest,
    ) -> Result<CompleteFollowUpResponse, UseCaseError> {
        actor.require("customer:write")?;

        let mut record = self
            .follow_up_repository
            .find(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("follow_up"))?;
        let now = clock::now();
        let before = &record.follow_up;
        let after = before.completed(now)?;
        let members = self.members.list(actor.workspace_id()).await?;
        let view = FollowUpView::new(actor, record.clone(), &members);
        if request.seen.is_some_and(|seen| !view.is_as(seen)) {
            return Err(changed_elsewhere());
        }
        let mut events = vec![follow_up_event(
            actor,
            AuditAction::Updated,
            Some(before),
            &after,
        )?];
        let result = request
            .result
            .map(|result| {
                let (kind, text) = result.record(before.data(), clock::business_date(now))?;
                let data = ActivityData {
                    author_id: Some(actor.user_id()),
                    occurred_at: now,
                    content: ActivityContent::Record {
                        target: before.data().deal_id.map_or(
                            ActivityTarget::Contact(before.data().contact_id),
                            ActivityTarget::Deal,
                        ),
                        kind,
                        text,
                        amount_cents: None,
                        proposal: None,
                    },
                };
                Activity::new(actor.workspace_id(), data, now)
            })
            .transpose()?;
        if let Some(result) = &result {
            events.push(activity_event(actor, AuditAction::Created, None, result)?);
        }
        self.follow_up_repository
            .complete(actor.into(), &after, result.as_ref(), &events)
            .await?;
        record.follow_up = after;

        Ok(CompleteFollowUpResponse {
            data: FollowUpView::new(actor, record, &members),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryFollowUpRepository;
    use crate::application::usecases::follow_up::tests::{follow_up, person};
    use crate::enterprise::entities::{FollowUp, FollowUpData};
    use crate::test_support::actor;

    #[tokio::test]
    async fn the_result_becomes_an_activity_of_the_deal_or_else_of_the_contact() {
        let workspace_id = Uuid::now_v7();
        let ana = person("Ana Inventada", true);
        let [quiet, of_contact] = [(); 2].map(|()| follow_up(workspace_id, &ana));
        let deal_id = Uuid::now_v7();
        let data = FollowUpData {
            deal_id: Some(deal_id),
            ..quiet.data().clone()
        };
        let of_deal = FollowUp::new(workspace_id, data).unwrap();
        let follow_ups = Arc::new(
            InMemoryFollowUpRepository::default()
                .with(quiet.clone())
                .with(of_contact.clone())
                .with(of_deal.clone()),
        );
        let use_case = CompleteFollowUpUseCase::new(
            follow_ups.clone(),
            Arc::new(InMemoryMemberDirectory::default().with(workspace_id, ana)),
        );
        let complete = async |actor: &Actor, id, kind: Option<RecordKind>, text: &str| {
            let result = kind.map(|kind| FollowUpResult::Record {
                kind,
                text: Some(text.into()),
            });
            let result = use_case
                .handle(
                    actor,
                    CompleteFollowUpRequest {
                        id,
                        result,
                        seen: None,
                    },
                )
                .await;
            result.map_or_else(|error| error.status().as_u16(), |_| 200)
        };

        let writer = actor(workspace_id, &["customer:write"]);
        let reader = actor(workspace_id, &["customer:read"]);
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        let note = Some(RecordKind::Note);
        assert_eq!(complete(&reader, quiet.id(), None, "").await, 403);
        assert_eq!(complete(&stranger, quiet.id(), None, "").await, 404);
        assert_eq!(complete(&writer, quiet.id(), note, " ").await, 422);
        assert!(follow_ups.events().is_empty());

        assert_eq!(complete(&writer, quiet.id(), None, "").await, 200);
        assert_eq!(complete(&writer, quiet.id(), None, "").await, 409);
        assert!(follow_ups.results().is_empty());
        assert_eq!(complete(&writer, of_contact.id(), note, "Ok").await, 200);
        let call = Some(RecordKind::Call);
        assert_eq!(complete(&writer, of_deal.id(), call, "Atendeu").await, 200);
        let targets: Vec<ActivityTarget> = follow_ups
            .results()
            .iter()
            .map(|activity| {
                assert_eq!(activity.data().author_id, Some(writer.user_id()));
                match activity.data().content {
                    ActivityContent::Record { target, .. } => target,
                    ActivityContent::History { .. } => panic!("not a record"),
                }
            })
            .collect();
        let contact_id = of_contact.data().contact_id;
        assert_eq!(
            targets,
            [
                ActivityTarget::Contact(contact_id),
                ActivityTarget::Deal(deal_id)
            ]
        );
        assert_eq!(follow_ups.events().len(), 5);
        let changes = &follow_ups.events()[0].payload["changes"];
        assert_eq!(*changes, serde_json::json!({ "completed": true }));
    }
}
