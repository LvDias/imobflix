use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::repositories::traits::MorningEmailRepository;
use crate::enterprise::entities::{PersonEvent, PersonEventKind};

pub struct UpdateMorningEmailRequest {
    pub enabled: bool,
}

pub struct UpdateMorningEmailResponse {
    pub data: bool,
}

pub struct UpdateMorningEmailUseCase {
    pub morning_email_repository: Arc<dyn MorningEmailRepository>,
    pub is_available: bool,
}

impl UpdateMorningEmailUseCase {
    pub async fn handle(
        &self,
        user: &SignedInUser,
        request: UpdateMorningEmailRequest,
    ) -> Result<UpdateMorningEmailResponse, UseCaseError> {
        let UpdateMorningEmailRequest { enabled } = request;
        if enabled && !self.is_available {
            return Err(UseCaseError::validation(
                "enabled",
                "O e-mail da manhã não está disponível agora.",
            ));
        }
        let kind = match enabled {
            true => PersonEventKind::MorningEmailTurnedOn,
            false => PersonEventKind::MorningEmailTurnedOff,
        };
        let event = PersonEvent::by(user, kind, clock::now());
        self.morning_email_repository.turn(enabled, &event).await?;
        Ok(UpdateMorningEmailResponse { data: enabled })
    }
}
