use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{contacts, deals};

pub const LIVE: &str = "(CASE WHEN t.deal_id IS NULL \
     THEN EXISTS (SELECT 1 FROM customers.contacts c \
          WHERE c.workspace_id = t.workspace_id AND c.id = t.contact_id AND c.deleted_at IS NULL) \
     ELSE EXISTS (SELECT 1 FROM customers.deals d \
          WHERE d.workspace_id = t.workspace_id AND d.id = t.deal_id AND d.deleted_at IS NULL) END)";

pub async fn hold(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    if let Some(contact_id) = contact_id {
        contacts::hold(conn, workspace_id, &[contact_id])
            .await
            .map_err(gone("contact_id", "Este cliente não está mais cadastrado."))?;
    }
    if let Some(deal_id) = deal_id {
        deals::hold(conn, workspace_id, deal_id)
            .await
            .map_err(gone("deal_id", "Este negócio não existe mais."))?;
    }
    Ok(())
}

fn gone(field: &'static str, message: &'static str) -> impl Fn(UseCaseError) -> UseCaseError {
    move |error| match error {
        UseCaseError::NotFound(_) => UseCaseError::validation(field, message),
        error => error,
    }
}
