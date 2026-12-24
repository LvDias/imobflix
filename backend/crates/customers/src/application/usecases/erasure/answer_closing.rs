use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use super::authorize_manager;
use crate::application::audit::erasure_request_event;
use crate::application::ports::{MemberDirectory, PasswordCheck};
use crate::application::repositories::traits::{ClosingAnswer, ClosingAnswerRepository};

pub struct AnswerClosingRequest {
    pub id: Uuid,
    pub keeps: bool,
    pub closing_ids: Vec<Uuid>,
    pub current_password: String,
    pub ip_subject: String,
}

pub struct AnswerClosingUseCase {
    pub answers: Arc<dyn ClosingAnswerRepository>,
    pub passwords: Arc<dyn PasswordCheck>,
    pub members: Arc<dyn MemberDirectory>,
}

impl AnswerClosingUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        request: AnswerClosingRequest,
    ) -> Result<(), UseCaseError> {
        authorize_manager(actor)?;
        // A no leads to the erasure, as asking for it does.
        if !request.keeps {
            self.passwords
                .check(
                    actor.user_id(),
                    &request.current_password,
                    &request.ip_subject,
                )
                .await?;
        }
        let step = if request.keeps {
            "closing_confirmed"
        } else {
            "closing_refused"
        };
        let answer = ClosingAnswer {
            keeps: request.keeps,
            seen: request.closing_ids,
        };
        let people = self.members.list(actor.workspace_id()).await?.into();
        let audit = |change| erasure_request_event(actor, step, change);
        self.answers
            .answer(
                actor.into(),
                request.id,
                answer,
                &people,
                clock::now(),
                &audit,
            )
            .await
    }
}
