use async_trait::async_trait;
use auth::{AccountSheets, Sheet};
use customers::{CONTACT_COLUMNS, DEAL_COLUMNS};
use shared_kernel::{Encryption, SheetPage, UseCaseError};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

const CONTACTS: &str = "clientes.csv";
const DEALS: &str = "negocios.csv";

/// The sheets of the file of the whole account. The properties and the finance enter here, one line in each function.
pub struct SheetsOfModules {
    pub pool: PgPool,
    pub encryption: Encryption,
}

#[async_trait]
impl AccountSheets for SheetsOfModules {
    fn sheets(&self) -> Vec<Sheet> {
        vec![
            Sheet {
                file: CONTACTS,
                columns: &CONTACT_COLUMNS,
            },
            Sheet {
                file: DEALS,
                columns: &DEAL_COLUMNS,
            },
        ]
    }

    async fn page(
        &self,
        workspace_id: Uuid,
        file: &str,
        after: Option<Uuid>,
    ) -> Result<SheetPage, UseCaseError> {
        let pool = &self.pool;
        match file {
            CONTACTS => customers::contact_sheet(pool, &self.encryption, workspace_id, after).await,
            DEALS => customers::deal_sheet(pool, workspace_id, after).await,
            _ => Err(UseCaseError::Internal(format!("no sheet is {file}"))),
        }
    }

    async fn left_out(&self, workspace_id: Uuid) -> Result<i64, UseCaseError> {
        customers::contacts_left_out(&self.pool, workspace_id).await
    }

    async fn somebody_left_since(
        &self,
        workspace_id: Uuid,
        since: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        customers::somebody_left_since(&self.pool, workspace_id, since).await
    }
}
