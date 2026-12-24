use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{
    ErasedProperties, Exported, ExportedAuthorization, ExportedProperty, OwnedProperty,
    PropertiesPreview,
};

/// The properties of who the transaction already holds. The implementation locks them by id,
/// after the contacts and the deals (ADR 0004).
#[async_trait]
pub trait OwnedProperties: Send + Sync {
    /// Without the removed ones.
    async fn owns_any(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    /// An owner, or who gave an authorization, also of a removed property.
    async fn is_named(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    async fn list(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<OwnedProperty>, UseCaseError>;

    async fn preview(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<PropertiesPreview, UseCaseError>;

    async fn export_authorizations(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedAuthorization>>, UseCaseError>;

    async fn export(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedProperty>>, UseCaseError>;

    async fn move_owner(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        kept_and_removed: [Uuid; 2],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// The ones that were emptied, because nobody else owns them.
    async fn erase_owner(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ErasedProperties, UseCaseError>;
}
