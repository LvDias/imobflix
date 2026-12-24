use std::sync::{Arc, Mutex, PoisonError};

use auth::{RateLimit, RateLimiter};
use axum::extract::{MatchedPath, Request, State};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::{RequestExt, Router};
use shared_kernel::{Actor, UseCaseError, clock};
use time::Duration;
use uuid::Uuid;

pub const FILE_ROUTES: [(&str, &str, Option<&str>); 3] = [
    ("POST", "/api/contact-documents", Some("customer:document")),
    ("PUT", "/api/profile/photo", None),
    ("PUT", "/api/profile/creci-card", None),
];
const RETRY_WHEN_BUSY: Duration = Duration::seconds(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadLimits {
    pub per_person_per_day: usize,
    pub per_account_per_day: usize,
    pub at_once: usize,
    pub at_once_per_person: usize,
}

impl Default for UploadLimits {
    fn default() -> Self {
        Self {
            per_person_per_day: 200,
            per_account_per_day: 1_000,
            at_once: 8,
            at_once_per_person: 3,
        }
    }
}

struct Uploads {
    limits: UploadLimits,
    limiter: Arc<RateLimiter>,
    in_progress: Mutex<Vec<Uuid>>,
}

struct Slot {
    uploads: Arc<Uploads>,
    user_id: Uuid,
}

impl Slot {
    fn take(uploads: &Arc<Uploads>, user_id: Uuid) -> Result<Self, UseCaseError> {
        let limits = uploads.limits;
        let mut in_progress = uploads
            .in_progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let own = in_progress.iter().filter(|id| **id == user_id).count();
        if in_progress.len() >= limits.at_once || own >= limits.at_once_per_person {
            return Err(UseCaseError::RateLimited {
                retry_after: RETRY_WHEN_BUSY,
            });
        }
        in_progress.push(user_id);
        Ok(Self {
            uploads: uploads.clone(),
            user_id,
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
        if let Some(position) = in_progress.iter().position(|id| *id == self.user_id) {
            in_progress.swap_remove(position);
        }
    }
}

pub fn limit(api: Router, limits: UploadLimits, limiter: Arc<RateLimiter>) -> Router {
    let uploads = Arc::new(Uploads {
        limits,
        limiter,
        in_progress: Mutex::default(),
    });
    api.layer(middleware::from_fn_with_state(uploads, before_the_body))
}

async fn before_the_body(
    State(uploads): State<Arc<Uploads>>,
    mut request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    let Some(permission) = file_route(&request) else {
        return Ok(next.run(request).await);
    };
    let actor = request.extract_parts::<Actor>().await?;
    if let Some(permission) = permission {
        actor.require(permission)?;
    }
    let _slot = Slot::take(&uploads, actor.user_id())?;
    let per_person = RateLimit::daily(
        "app.file_uploads_per_user",
        uploads.limits.per_person_per_day,
    );
    let per_account = RateLimit::daily(
        "app.file_uploads_per_workspace",
        uploads.limits.per_account_per_day,
    );
    let _ = uploads
        .limiter
        .reserve(
            &[
                (per_person, &actor.user_id().to_string()),
                (per_account, &actor.workspace_id().to_string()),
            ],
            clock::now(),
        )
        .await?;
    Ok(next.run(request).await)
}

fn file_route(request: &Request) -> Option<Option<&'static str>> {
    let path = request.extensions().get::<MatchedPath>()?.as_str();
    let method = request.method().as_str();
    FILE_ROUTES
        .iter()
        .find(|route| (route.0, route.1) == (method, path))
        .map(|route| route.2)
}
