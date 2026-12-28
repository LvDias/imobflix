use async_trait::async_trait;
use shared_kernel::{SheetPage, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

pub struct Sheet {
    /// The name of the file, which also says which one to read.
    pub file: &'static str,
    pub columns: &'static [&'static str],
}

/// The work of an account, which other modules keep. Another module enters as more sheets.
#[async_trait]
pub trait AccountSheets: Send + Sync {
    fn sheets(&self) -> Vec<Sheet>;

    async fn page(
        &self,
        workspace_id: Uuid,
        file: &str,
        after: Option<Uuid>,
    ) -> Result<SheetPage, UseCaseError>;

    /// How many customers only a request to erase keeps out.
    async fn left_out(&self, workspace_id: Uuid) -> Result<i64, UseCaseError>;

    async fn somebody_left_since(
        &self,
        workspace_id: Uuid,
        since: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;
}
