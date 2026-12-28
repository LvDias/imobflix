use std::sync::Arc;

use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, SignedInUser, UseCaseError, clock,
};
use uuid::Uuid;

use super::{in_progress, require_holder};
use crate::application::identity::{ConfirmedIdentity, IdentityCheck};
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::{AccountExportRepository, OwnDataRepository};
use crate::application::usecases::own_data::{held_until, on_hold};
use crate::enterprise::entities::{AccountExport, AccountExportStatus};
use crate::enterprise::value_objects::RateLimit;

pub struct Confirmation {
    pub current_password: String,
    pub code: String,
    pub ip_subject: String,
}

pub struct RequestAccountExportUseCase {
    pub account_export_repository: Arc<dyn AccountExportRepository>,
    pub own_data_repository: Arc<dyn OwnDataRepository>,
    pub identity_check: IdentityCheck,
    pub rate_limiter: Arc<RateLimiter>,
    pub exports_per_account: RateLimit,
}

impl RequestAccountExportUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        signed_in: &SignedInUser,
        request: Confirmation,
    ) -> Result<AccountExport, UseCaseError> {
        let exports = self.account_export_repository.as_ref();
        require_holder(actor, exports).await?;
        let now = clock::now();
        if let Some(until) =
            held_until(self.own_data_repository.as_ref(), actor.user_id(), now).await?
        {
            return Err(on_hold(until, now));
        }
        let last = exports.last(actor.workspace_id(), actor.user_id()).await?;
        if last.is_some_and(|last| {
            matches!(
                last.status,
                AccountExportStatus::Waiting | AccountExportStatus::Building
            )
        }) {
            return Err(in_progress());
        }
        let (password, code) = (&request.current_password, Some(request.code.as_str()));
        let identity = self
            .identity_check
            .confirm(signed_in, password, code, &request.ip_subject, now)
            .await?;
        let export = AccountExport {
            id: Uuid::now_v7(),
            workspace_id: actor.workspace_id(),
            user_id: actor.user_id(),
            status: AccountExportStatus::Waiting,
            asked_at: now,
            started_at: None,
            expires_at: None,
        };
        let ended = self.record(actor, &export, &identity).await;
        self.identity_check.finish(identity, ended, now).await?;
        Ok(export)
    }

    /// Only a request that is taken counts in the day.
    async fn record(
        &self,
        actor: &Actor,
        export: &AccountExport,
        identity: &ConfirmedIdentity,
    ) -> Result<(), UseCaseError> {
        let changes = AuditChanges::new();
        let audit = AuditEntry::new(
            actor,
            AuditAction::Created,
            "account_export",
            export.id,
            changes,
        )
        .into_event(export.workspace_id)?;
        let account = export.workspace_id.to_string();
        let limits = [(self.exports_per_account, account.as_str())];
        let reserved = self.rate_limiter.reserve(&limits, export.asked_at).await;
        let reservation = reserved.map_err(limit_reached)?;
        let recorded = self
            .account_export_repository
            .request(export, identity, &audit)
            .await;
        if recorded.is_err()
            && let Err(error) = self.rate_limiter.release(reservation).await
        {
            tracing::error!(%error, "a file of the account that was not taken still counts");
        }
        recorded
    }
}

fn limit_reached(error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::DailyLimitReached { retry_after } => UseCaseError::LimitReached {
            code: "account_export_limit",
            message: "Esta conta já pediu 2 arquivos hoje. Tente de novo amanhã.".into(),
            retry_after: Some(retry_after),
        },
        error => error,
    }
}
