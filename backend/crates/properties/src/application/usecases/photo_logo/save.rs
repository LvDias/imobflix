use shared_kernel::{Actor, AuditAction, UseCaseError};
use tokio::sync::Semaphore;

use super::{PhotoLogoDesk, PhotoLogoView};
use crate::application::audit::photo_logo_event;
use crate::application::ports::UnusableLogo;
use crate::application::repositories::traits::PhotoLogoChange;
use crate::application::usecases::photo::send::is_refusal;
use crate::application::usecases::property::MANAGE_SITE;
use crate::enterprise::entities::PhotoLogo;
use crate::enterprise::value_objects::{PhotoFile, PhotoKind};

pub const MAX_LOGO_BYTES: usize = 5 * 1024 * 1024;

/// A large one takes more than 100 MB open, and the job of the photos may be at its worst.
static ONE_AT_A_TIME: Semaphore = Semaphore::const_new(1);

pub fn too_heavy() -> UseCaseError {
    UseCaseError::validation("logo", "A logo passa de 5 MB. Envie uma versão menor.")
}

pub struct SavePhotoLogoRequest {
    pub version: i32,
    pub bytes: Vec<u8>,
}

pub struct SavePhotoLogoResponse {
    pub data: PhotoLogoView,
}

pub struct SavePhotoLogoUseCase {
    desk: PhotoLogoDesk,
}

impl SavePhotoLogoUseCase {
    pub fn new(desk: PhotoLogoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SavePhotoLogoRequest,
    ) -> Result<SavePhotoLogoResponse, UseCaseError> {
        actor.require(MANAGE_SITE)?;
        if request.bytes.len() > MAX_LOGO_BYTES {
            return Err(too_heavy());
        }
        let file = PhotoFile::parse(request.bytes, PhotoKind::Property).map_err(|_| {
            UseCaseError::validation("logo", "A logo precisa ser um arquivo JPG, PNG ou WebP.")
        })?;
        let png = self.small(file).await?;

        let workspace_id = actor.workspace_id();
        let audit = photo_logo_event(actor, AuditAction::Updated)?;
        let key = PhotoLogo::new_key();
        let put = self.desk.storage.put(workspace_id, &key, png, "image/png");
        put.await?;
        let change = PhotoLogoChange {
            version: request.version,
            storage_key: Some(key.clone()),
        };
        let changed = self
            .desk
            .photo_repository
            .change_logo(actor, &change, audit);
        match changed.await {
            Ok(Some(replaced)) => self.desk.erase(workspace_id, &replaced).await,
            Ok(None) => {}
            Err(error) => {
                if is_refusal(&error) {
                    self.desk.erase(workspace_id, &key).await;
                }
                return Err(error);
            }
        }
        let data = self.desk.view(actor).await?;
        Ok(SavePhotoLogoResponse { data })
    }

    /// Away from the connections, and a decoder that breaks is only a file that cannot be read. Whoever gives up does
    /// not pass the turn: what is being opened goes on until the end.
    async fn small(&self, file: PhotoFile) -> Result<Vec<u8>, UseCaseError> {
        let turn = ONE_AT_A_TIME.acquire().await;
        let turn = turn.map_err(|_| UseCaseError::Internal("no turn to open a logo".into()))?;
        let preparer = self.desk.logo_preparer.clone();
        let prepared = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            preparer.prepare_logo(file)
        });
        match prepared.await {
            Ok(Ok(png)) => Ok(png),
            Ok(Err(UnusableLogo::TooLarge)) => Err(UseCaseError::validation(
                "logo",
                "A logo é grande demais. Envie uma versão menor.",
            )),
            Ok(Err(UnusableLogo::Unreadable)) | Err(_) => Err(UseCaseError::validation(
                "logo",
                "Não foi possível ler esta logo. Envie outro arquivo.",
            )),
        }
    }
}
