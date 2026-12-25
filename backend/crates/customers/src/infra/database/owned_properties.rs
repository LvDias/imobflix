use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{
    ErasedProperties, Exported, ExportedAuthorization, ExportedProperty, ExportedRental,
    ExportedRentalTransfer, OwnedProperty, PersonRental, PropertiesPreview,
};

/// The properties of who the transaction already holds. The implementation locks them by id,
/// after the contacts and the deals (ADR 0004).
#[async_trait]
pub trait OwnedProperties: Send + Sync {
    /// Every one that the person owns, authorized or rents. Before reading what keeps their data, and
    /// before `move_owner` and `erase_owner`, which only wait for the same ones.
    async fn lock(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<(), UseCaseError>;

    /// Also of removed properties, and of the ones the person does not own.
    async fn list_rentals(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<PersonRental>, UseCaseError>;

    async fn export_rentals(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedRental>>, UseCaseError>;

    /// Of each development, also of a removed one: a deal of the person names the development.
    async fn developer_names(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        development_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, String)>, UseCaseError>;

    /// The ones made to the person, also in a rental that they left.
    async fn export_rental_transfers(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedRentalTransfer>>, UseCaseError>;

    /// Without the removed ones.
    async fn owns_any(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    /// An owner, who gave an authorization or who is in a rental, also of a removed property.
    async fn is_named(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    /// The captors of the brokers' own properties, also of removed ones, that name any of these people.
    async fn captors(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;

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

    /// The ones that were emptied, because nobody else owns them. The caller already saw, with
    /// the properties held, that no rental keeps the data.
    async fn erase_owner(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ErasedProperties, UseCaseError>;
}

const NAMED_THERE: &str =
    "Esta mudança não pode ser feita agora. Fale com o titular ou um administrador.";

/// A broker's own property only names customers that the broker brought. The caller holds these people,
/// and `brought_by` is who will have brought them.
pub async fn refuse_named_by_another_captor(
    properties: &dyn OwnedProperties,
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_ids: &[Uuid],
    brought_by: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let captors = properties.captors(conn, workspace_id, contact_ids).await?;
    // The property is not named: the person may not see it.
    match captors.iter().all(|captor| Some(*captor) == brought_by) {
        true => Ok(()),
        false => Err(UseCaseError::Refused(NAMED_THERE.into())),
    }
}
