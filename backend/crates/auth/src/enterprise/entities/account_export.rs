use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountExportStatus {
    Waiting,
    Building,
    Ready,
    Failed,
    TooLarge,
    Removed,
}

impl AccountExportStatus {
    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        Ok(match value {
            "waiting" => Self::Waiting,
            "building" => Self::Building,
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            "too_large" => Self::TooLarge,
            "removed" => Self::Removed,
            _ => {
                return Err(UseCaseError::Internal(format!(
                    "unknown status {value} of an account export"
                )));
            }
        })
    }
}

/// A request of the holder for the file with the work of the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountExport {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub status: AccountExportStatus,
    pub asked_at: OffsetDateTime,
    pub started_at: Option<OffsetDateTime>,
    pub expires_at: Option<OffsetDateTime>,
}

impl AccountExport {
    pub const FOLDER: &str = "account-exports";

    /// It comes from the id, so that no file is ever in the storage without a row that knows it.
    pub fn storage_key(&self) -> String {
        format!("{}/{}.zip", Self::FOLDER, self.id)
    }

    pub fn is_open_to_download(&self, now: OffsetDateTime) -> bool {
        self.status == AccountExportStatus::Ready
            && self.expires_at.is_some_and(|expires_at| expires_at > now)
    }
}
