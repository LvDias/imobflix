use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::{MAX_REASON, authorize_manager, store};
use crate::application::audit::erasure_request_event;
use crate::application::ports::{MemberDirectory, PasswordCheck};
use crate::application::repositories::traits::{
    ErasureRequestRepository, KeptFrom, NewErasureRequest, OpenErasure, ShownToErase,
};
use crate::enterprise::entities::{ErasureStatus, ErasureTarget};
use crate::enterprise::value_objects::{retention, text};

pub struct RequestErasureRequest {
    pub contact_id: Uuid,
    pub target: ErasureTarget,
    pub shown: ShownToErase,
    pub reason: String,
    pub current_password: String,
    pub ip_subject: String,
    pub file: Option<Vec<u8>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ErasureAttempt {
    Opened(Uuid),
    Retained { from: KeptFrom, allowed_on: Date },
}

pub struct RequestErasureResponse {
    pub data: ErasureAttempt,
}

pub struct RequestErasureUseCase {
    pub requests: Arc<dyn ErasureRequestRepository>,
    pub passwords: Arc<dyn PasswordCheck>,
    pub storage: Arc<dyn Storage>,
    pub members: Arc<dyn MemberDirectory>,
}

fn retained(from: KeptFrom) -> RequestErasureResponse {
    RequestErasureResponse {
        data: ErasureAttempt::Retained {
            from,
            allowed_on: retention::may_erase_from(from.closed_on),
        },
    }
}

impl RequestErasureUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RequestErasureRequest,
    ) -> Result<RequestErasureResponse, UseCaseError> {
        authorize_manager(actor)?;
        let reason = text::required(
            "reason",
            request.reason,
            MAX_REASON,
            "Diga por que os dados serão apagados.",
        )?;
        self.passwords
            .check(
                actor.user_id(),
                &request.current_password,
                &request.ip_subject,
            )
            .await?;
        let attachment = match request.file {
            Some(bytes) => {
                let (contact_id, target) = (request.contact_id, request.target);
                let checked = self.requests.check_opening(
                    actor.into(),
                    contact_id,
                    target,
                    &request.shown,
                    clock::now(),
                );
                if let Some(from) = checked.await? {
                    return Ok(retained(from));
                }
                Some(store(self.storage.as_ref(), actor.workspace_id(), bytes).await?)
            }
            None => None,
        };
        let audit = |change| erasure_request_event(actor, ErasureStatus::Open.as_str(), change);
        let people = self.members.list(actor.workspace_id()).await?.into();
        let new = NewErasureRequest {
            author_id: actor.user_id(),
            contact_id: request.contact_id,
            target: request.target,
            reason: &reason,
            shown: &request.shown,
            attachment,
            people: &people,
        };
        let opened = self
            .requests
            .open(actor.into(), new, clock::now(), &audit)
            .await?;
        Ok(match opened {
            OpenErasure::Opened(id) => RequestErasureResponse {
                data: ErasureAttempt::Opened(id),
            },
            OpenErasure::Retained(from) => retained(from),
        })
    }
}
