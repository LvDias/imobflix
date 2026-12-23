use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError, clock};
use uuid::Uuid;

use super::{MAX_REASON, authorize_manager, authorize_member, store};
use crate::application::audit::erasure_request_event;
use crate::application::repositories::traits::{ErasureAnswer, ErasureRequestRepository};
use crate::enterprise::value_objects::text;

pub enum ErasureReply {
    Contest { reason: String },
    Attach { file: Vec<u8> },
    Cancel,
}

pub struct AnswerErasureRequest {
    pub id: Uuid,
    pub reply: ErasureReply,
}

pub struct AnswerErasureUseCase {
    pub requests: Arc<dyn ErasureRequestRepository>,
    pub storage: Arc<dyn Storage>,
}

impl AnswerErasureUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        request: AnswerErasureRequest,
    ) -> Result<(), UseCaseError> {
        let (step, answer) = match request.reply {
            ErasureReply::Contest { reason } => {
                actor.require("customer:write")?;
                authorize_member(actor)?;
                let missing = "Diga por que você contesta.";
                let reason = text::required("reason", reason, MAX_REASON, missing)?;
                ("contested", ErasureAnswer::Contest { reason })
            }
            ErasureReply::Attach { file } => {
                authorize_manager(actor)?;
                let file = store(self.storage.as_ref(), actor.workspace_id(), file).await?;
                ("attached", ErasureAnswer::Attach(file))
            }
            ErasureReply::Cancel => {
                authorize_manager(actor)?;
                ("cancelled", ErasureAnswer::Cancel)
            }
        };
        let audit = |change| erasure_request_event(actor, step, change);
        self.requests
            .answer(actor.into(), request.id, answer, clock::now(), &audit)
            .await
    }
}
