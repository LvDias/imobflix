mod creci_check;
mod dto;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, SignedInUser, UseCaseError};
use utoipa::OpenApi;

use self::dto::{
    BankDetailsBody, ContactBody, CreciBody, IdentificationBody, PresentationBody, ProfileResponse,
    RevealBody, RevealResponse, RevealedDto, ServiceAreaBody,
};
use crate::application::usecases::profile::get::{GetProfileRequest, GetProfileUseCase};
use crate::application::usecases::profile::remove_file::{
    RemoveProfileFileRequest, RemoveProfileFileUseCase,
};
use crate::application::usecases::profile::reveal::{
    RevealProfileFieldRequest, RevealProfileFieldUseCase,
};
use crate::application::usecases::profile::update_step::{
    UpdateProfileStepRequest, UpdateProfileStepUseCase,
};
use crate::application::usecases::profile::upload_file::{
    UploadProfileFileRequest, UploadProfileFileUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::value_objects::{ImageFile, MAX_IMAGE_BYTES, ProfileFile, SensitiveField};
use crate::infra::database::PostgresProfileRepository;

#[derive(OpenApi)]
#[openapi(paths(
    get_profile,
    update_identification,
    update_creci,
    update_contact,
    update_service_area,
    update_presentation,
    update_bank_details,
    reveal_field,
    upload_photo,
    remove_photo,
    upload_creci_card,
    remove_creci_card,
    creci_check::request_creci_check
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ProfileState {
    get: Arc<GetProfileUseCase>,
    update_step: Arc<UpdateProfileStepUseCase>,
    reveal: Arc<RevealProfileFieldUseCase>,
    upload_file: Arc<UploadProfileFileUseCase>,
    remove_file: Arc<RemoveProfileFileUseCase>,
}

pub fn router(context: &AuthContext) -> Router {
    let repository = Arc::new(PostgresProfileRepository::new(
        context.pool.clone(),
        context.secrets.clone(),
    ));
    let storage = &context.storage;
    let state = ProfileState {
        get: Arc::new(GetProfileUseCase::new(repository.clone(), storage.clone())),
        update_step: Arc::new(UpdateProfileStepUseCase::new(
            repository.clone(),
            storage.clone(),
        )),
        reveal: Arc::new(RevealProfileFieldUseCase::new(
            repository.clone(),
            storage.clone(),
            context.rate_limiter.clone(),
            context.config.limits.reveals_per_user,
        )),
        upload_file: Arc::new(UploadProfileFileUseCase::new(
            repository.clone(),
            storage.clone(),
        )),
        remove_file: Arc::new(RemoveProfileFileUseCase::new(repository, storage.clone())),
    };
    let files = Router::new()
        .route("/profile/photo", put(upload_photo).delete(remove_photo))
        .route(
            "/profile/creci-card",
            put(upload_creci_card).delete(remove_creci_card),
        )
        .layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES));
    Router::new()
        .route("/profile", get(get_profile))
        .route("/profile/identification", put(update_identification))
        .route("/profile/creci", put(update_creci))
        .route("/profile/contact", put(update_contact))
        .route("/profile/service-area", put(update_service_area))
        .route("/profile/presentation", put(update_presentation))
        .route("/profile/bank-details", put(update_bank_details))
        .route("/profile/reveals", post(reveal_field))
        .route(
            "/profile/creci-check-requests",
            post(creci_check::request_creci_check),
        )
        .merge(files)
        .with_state(state)
}

type ProfileResult = Result<Json<ProfileResponse>, UseCaseError>;

#[utoipa::path(
    get,
    path = "/profile",
    tag = "profile",
    operation_id = "getProfile",
    responses(
        (status = 200, description = "Own profile; sensitive fields come masked", body = ProfileResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
    )
)]
async fn get_profile(State(state): State<ProfileState>, actor: Actor) -> ProfileResult {
    let response = state.get.handle(&actor, GetProfileRequest).await?;
    Ok(Json(response.data.into()))
}

macro_rules! step_handler {
    ($name:ident, $body:ident, $path:literal, $operation:literal) => {
        #[utoipa::path(
            put,
            path = $path,
            tag = "profile",
            operation_id = $operation,
            request_body = $body,
            responses(
                (status = 200, description = "Step saved; the whole profile comes back", body = ProfileResponse),
                (status = 401, description = "Not logged in", body = ErrorBody),
                (status = 403, description = "No workspace yet", body = ErrorBody),
                (status = 409, description = "The step was saved by another session", body = ErrorBody),
                (status = 422, description = "Invalid field", body = ErrorBody),
            )
        )]
        async fn $name(
            State(state): State<ProfileState>,
            actor: Actor,
            signed_in: SignedInUser,
            body: Result<Json<$body>, JsonRejection>,
        ) -> ProfileResult {
            let Json(body) = body?;
            let request = UpdateProfileStepRequest {
                version: body.version,
                change: body.try_into()?,
            };
            let response = state.update_step.handle(&actor, &signed_in, request).await?;
            Ok(Json(response.data.into()))
        }
    };
}

step_handler!(
    update_identification,
    IdentificationBody,
    "/profile/identification",
    "updateProfileIdentification"
);
step_handler!(
    update_creci,
    CreciBody,
    "/profile/creci",
    "updateProfileCreci"
);
step_handler!(
    update_contact,
    ContactBody,
    "/profile/contact",
    "updateProfileContact"
);
step_handler!(
    update_service_area,
    ServiceAreaBody,
    "/profile/service-area",
    "updateProfileServiceArea"
);
step_handler!(
    update_presentation,
    PresentationBody,
    "/profile/presentation",
    "updateProfilePresentation"
);
step_handler!(
    update_bank_details,
    BankDetailsBody,
    "/profile/bank-details",
    "updateProfileBankDetails"
);

#[utoipa::path(
    post,
    path = "/profile/reveals",
    tag = "profile",
    operation_id = "revealProfileField",
    request_body = RevealBody,
    responses(
        (status = 200, description = "Plain value, or a signed URL valid for 2 minutes for creci_card; enters the record of the person", body = RevealResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "The field is empty", body = ErrorBody),
        (status = 422, description = "Unknown field", body = ErrorBody),
        (status = 429, description = "More than 30 reveals in an hour, with Retry-After", body = ErrorBody),
    )
)]
async fn reveal_field(
    State(state): State<ProfileState>,
    actor: Actor,
    signed_in: SignedInUser,
    body: Result<Json<RevealBody>, JsonRejection>,
) -> Result<Json<RevealResponse>, UseCaseError> {
    let Json(body) = body?;
    let field = SensitiveField::parse("field", &body.field)?;
    let response = state
        .reveal
        .handle(&actor, &signed_in, RevealProfileFieldRequest { field })
        .await?;
    Ok(Json(RevealResponse {
        data: RevealedDto {
            value: response.data,
        },
    }))
}

fn unreadable_file(file: ProfileFile, rejection: &BytesRejection) -> UseCaseError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ImageFile::too_large(file)
    } else {
        UseCaseError::validation(file.as_str(), "O envio falhou. Tente de novo.")
    }
}

macro_rules! file_handlers {
    ($file:expr, $path:literal, $upload:ident, $upload_id:literal, $remove:ident, $remove_id:literal) => {
        #[utoipa::path(
            put,
            path = $path,
            tag = "profile",
            operation_id = $upload_id,
            request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a JPG, PNG or WebP image up to 10 MB"),
            responses(
                (status = 200, description = "File saved", body = ProfileResponse),
                (status = 401, description = "Not logged in", body = ErrorBody),
                (status = 403, description = "No workspace yet", body = ErrorBody),
                (status = 409, description = "server_full, with the message to show: the disk is almost full", body = ErrorBody),
                (status = 422, description = "Wrong type or too large", body = ErrorBody),
                (status = 429, description = "Too many files today or at the same time, with Retry-After", body = ErrorBody),
                (status = 502, description = "Storage unavailable", body = ErrorBody),
            )
        )]
        async fn $upload(
            State(state): State<ProfileState>,
            actor: Actor,
            signed_in: SignedInUser,
            bytes: Result<Bytes, BytesRejection>,
        ) -> ProfileResult {
            let bytes = bytes.map_err(|rejection| unreadable_file($file, &rejection))?;
            let request = UploadProfileFileRequest {
                file: $file,
                bytes: bytes.into(),
            };
            let response = state.upload_file.handle(&actor, &signed_in, request).await?;
            Ok(Json(response.data.into()))
        }

        #[utoipa::path(
            delete,
            path = $path,
            tag = "profile",
            operation_id = $remove_id,
            responses(
                (status = 200, description = "File removed", body = ProfileResponse),
                (status = 401, description = "Not logged in", body = ErrorBody),
                (status = 403, description = "No workspace yet", body = ErrorBody),
                (status = 502, description = "Storage unavailable", body = ErrorBody),
            )
        )]
        async fn $remove(
            State(state): State<ProfileState>,
            actor: Actor,
            signed_in: SignedInUser,
        ) -> ProfileResult {
            let request = RemoveProfileFileRequest { file: $file };
            let response = state.remove_file.handle(&actor, &signed_in, request).await?;
            Ok(Json(response.data.into()))
        }
    };
}

file_handlers!(
    ProfileFile::Photo,
    "/profile/photo",
    upload_photo,
    "uploadProfilePhoto",
    remove_photo,
    "removeProfilePhoto"
);
file_handlers!(
    ProfileFile::CreciCard,
    "/profile/creci-card",
    upload_creci_card,
    "uploadProfileCreciCard",
    remove_creci_card,
    "removeProfileCreciCard"
);

#[cfg(test)]
mod tests;
