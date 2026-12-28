use std::sync::{Arc, Mutex, PoisonError};

use auth::{RateLimit, RateLimiter};
use axum::extract::{MatchedPath, Request, State};
use axum::http::header::CONTENT_LENGTH;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::{RequestExt, Router};
use properties::Disk;
use shared_kernel::{Actor, UseCaseError, clock};
use time::Duration;
use uuid::Uuid;

/// Of properties, developments and floor plans: one space and one limit for all of them.
pub const PHOTOS: [&str; 3] = [
    "/api/properties/{id}/photos",
    "/api/developments/{id}/photos",
    "/api/developments/{id}/floor-plans/{floor_plan_id}/photos",
];
const STATEMENTS: &str = "/api/finance/books/{book_id}/statement-imports";
pub const STATEMENT_CONFIRMATION: &str =
    "/api/finance/books/{book_id}/statement-imports/{id}/confirmation";
pub const FILE_ROUTES: [(&str, &str, Option<&str>); 16] = [
    ("POST", "/api/contact-documents", Some("customer:document")),
    (
        "POST",
        "/api/contacts/{id}/erasure-requests",
        Some("customer:manage"),
    ),
    (
        "POST",
        "/api/erasure-requests/{id}/attachment",
        Some("customer:manage"),
    ),
    ("PUT", "/api/photo-logo", Some("workspace:write")),
    (
        "POST",
        "/api/properties/{id}/documents",
        Some("customer:document"),
    ),
    (
        "POST",
        "/api/properties/{id}/rentals/{rental_id}/files",
        Some("customer:document"),
    ),
    (
        "POST",
        "/api/properties/{id}/authorizations",
        Some("customer:document"),
    ),
    (
        "POST",
        "/api/properties/{id}/authorizations/{authorization_id}/file",
        Some("customer:document"),
    ),
    (
        "POST",
        "/api/developments/{id}/files",
        Some("property:write"),
    ),
    ("POST", PHOTOS[0], Some("property:write")),
    ("POST", PHOTOS[1], Some("property:write")),
    ("POST", PHOTOS[2], Some("property:write")),
    ("POST", STATEMENTS, Some("finance:access")),
    ("POST", STATEMENT_CONFIRMATION, Some("finance:access")),
    ("PUT", "/api/profile/photo", None),
    ("PUT", "/api/profile/creci-card", None),
];
/// What the forms with an optional file take without it, so a request to erase somebody without a
/// file is registered with the disk full.
const FORM_BYTES: u64 = 16 * 1024;
/// Who asks to be erased has a deadline in the law, so its file still enters with less space.
const ERASURE_FILES: [&str; 2] = [
    "/api/contacts/{id}/erasure-requests",
    "/api/erasure-requests/{id}/attachment",
];
const RETRY_WHEN_BUSY: Duration = Duration::seconds(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadLimits {
    pub per_person_per_day: usize,
    pub per_account_per_day: usize,
    pub photos_per_person_per_hour: usize,
    pub at_once: usize,
    pub at_once_per_account: usize,
    pub at_once_per_person: usize,
    pub seconds: usize,
}

impl Default for UploadLimits {
    fn default() -> Self {
        Self {
            per_person_per_day: 200,
            per_account_per_day: 1_000,
            photos_per_person_per_hour: 120,
            at_once: 10,
            at_once_per_account: 3,
            at_once_per_person: 2,
            seconds: 120,
        }
    }
}

struct Uploads {
    limits: UploadLimits,
    limiter: Arc<RateLimiter>,
    disk: Arc<dyn Disk>,
    in_progress: Mutex<Vec<Sender>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Sender {
    user_id: Uuid,
    workspace_id: Uuid,
}

struct Slot {
    uploads: Arc<Uploads>,
    sender: Sender,
}

impl Slot {
    fn take(uploads: &Arc<Uploads>, sender: Sender) -> Result<Self, UseCaseError> {
        let limits = uploads.limits;
        let mut in_progress = uploads
            .in_progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let count = |same: fn(&Sender, &Sender) -> bool| {
            let sending = in_progress.iter().filter(|other| same(other, &sender));
            sending.count()
        };
        if in_progress.len() >= limits.at_once
            || count(|a, b| a.workspace_id == b.workspace_id) >= limits.at_once_per_account
            || count(|a, b| a.user_id == b.user_id) >= limits.at_once_per_person
        {
            return Err(UseCaseError::RateLimited {
                retry_after: RETRY_WHEN_BUSY,
            });
        }
        in_progress.push(sender);
        Ok(Self {
            uploads: uploads.clone(),
            sender,
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut in_progress = self
            .uploads
            .in_progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(position) = in_progress.iter().position(|other| *other == self.sender) {
            in_progress.swap_remove(position);
        }
    }
}

pub fn limit(
    api: Router,
    limits: UploadLimits,
    limiter: Arc<RateLimiter>,
    disk: Arc<dyn Disk>,
) -> Router {
    let uploads = Arc::new(Uploads {
        limits,
        limiter,
        disk,
        in_progress: Mutex::default(),
    });
    api.layer(middleware::from_fn_with_state(uploads, before_the_body))
}

async fn before_the_body(
    State(uploads): State<Arc<Uploads>>,
    mut request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    let Some((path, permission)) = file_route(&request) else {
        return Ok(next.run(request).await);
    };
    let actor = request.extract_parts::<Actor>().await?;
    if let Some(permission) = permission {
        actor.require(permission)?;
    }
    let sender = Sender {
        user_id: actor.user_id(),
        workspace_id: actor.workspace_id(),
    };
    // A photo has a check of its own, which counts its versions and answers a repeated send. The
    // confirmation of a statement brings no file, and finishes what was already read.
    let is_photo = PHOTOS.contains(&path);
    if !is_photo && path != STATEMENT_CONFIRMATION {
        let kept_percent = if ERASURE_FILES.contains(&path) {
            10
        } else {
            20
        };
        check_disk(uploads.disk.as_ref(), kept_percent, &request)?;
    }
    let _slot = Slot::take(&uploads, sender)?;
    let [person, account] = [actor.user_id(), actor.workspace_id()].map(|id| id.to_string());
    let of_photos = RateLimit::rolling(
        "app.property_photos_per_user",
        uploads.limits.photos_per_person_per_hour,
        Duration::HOUR,
    );
    let per_person = RateLimit::daily(
        "app.file_uploads_per_user",
        uploads.limits.per_person_per_day,
    );
    let per_account = RateLimit::daily(
        "app.file_uploads_per_workspace",
        uploads.limits.per_account_per_day,
    );
    let limits = match path {
        _ if is_photo => vec![(of_photos, person.as_str())],
        STATEMENTS | STATEMENT_CONFIRMATION => Vec::new(),
        _ => vec![
            (per_person, person.as_str()),
            (per_account, account.as_str()),
        ],
    };
    if !limits.is_empty() {
        let _ = uploads.limiter.reserve(&limits, clock::now()).await?;
    }
    let deadline = std::time::Duration::from_secs(uploads.limits.seconds as u64);
    tokio::time::timeout(deadline, next.run(request))
        .await
        .map_err(|_| {
            UseCaseError::validation(
                "file",
                "O envio demorou demais. Tente de novo com uma internet melhor ou um arquivo menor.",
            )
        })
}

fn check_disk(disk: &dyn Disk, kept_percent: u64, request: &Request) -> Result<(), UseCaseError> {
    let length = request.headers().get(CONTENT_LENGTH);
    let length: Option<u64> = length.and_then(|value| value.to_str().ok()?.parse().ok());
    if length.is_some_and(|bytes| bytes <= FORM_BYTES)
        || disk.space()?.keeps_free(kept_percent, length.unwrap_or(0))
    {
        return Ok(());
    }
    tracing::error!("a file was refused: the disk of the server is almost full");
    Err(UseCaseError::LimitReached {
        code: "server_full",
        message: "O envio de arquivos está parado por falta de espaço no Imobflix. \
                  Nenhum arquivo foi apagado. Tente de novo mais tarde."
            .into(),
        retry_after: None,
    })
}

pub fn is_file(request: &Request) -> bool {
    file_route(request).is_some()
}

fn file_route(request: &Request) -> Option<(&'static str, Option<&'static str>)> {
    let path = request.extensions().get::<MatchedPath>()?.as_str();
    let method = request.method().as_str();
    FILE_ROUTES
        .iter()
        .find(|route| (route.0, route.1) == (method, path))
        .map(|route| (route.1, route.2))
}
