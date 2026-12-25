use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::application::people::Entering;
use crate::application::scope::Writer;
use crate::enterprise::value_objects::BelongsTo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldCustomer {
    pub id: Uuid,
    /// The member, when it was a broker and not the agency.
    pub brought_by: Option<Uuid>,
    /// Only by `hold_for_rental`.
    pub is_asked_to_be_erased: bool,
    /// Only by `hold_for_rental`: a held deal keeps them after their broker left.
    pub is_retained: bool,
}

/// Somebody whom a property names, whoever sees them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedCustomer {
    pub id: Uuid,
    /// The member, when it was a broker and not the agency.
    pub brought_by: Option<Uuid>,
    /// Somebody asked to erase their data, or a held deal keeps them after their broker left.
    pub is_held: bool,
}

/// Until the transaction ends, none of the answered customers can be removed, merged or anonymized, nor
/// change who brought them (ADR 0004). Who already was, or is of another account, is left out. All of them
/// in one statement, by id.
#[async_trait]
pub trait OwnerLock: Send + Sync {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        entering: &Entering,
    ) -> Result<Vec<HeldCustomer>, UseCaseError>;

    /// The same, for who enters a rental: says of whom somebody asked to erase the data, unless the actor may
    /// decide it. Who the actor does not see is then left out, without the reason.
    async fn hold_for_rental(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        entering: &Entering,
    ) -> Result<Vec<HeldCustomer>, UseCaseError>;

    /// All of these, also the removed ones and the ones that the actor does not see: the caller tells nobody what it
    /// finds. Holds them as `hold` does, or only reads them when the property is already locked.
    async fn read_named(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        ids: &[Uuid],
        is_held: bool,
    ) -> Result<Vec<NamedCustomer>, UseCaseError>;
}

pub fn has_all(held: &[HeldCustomer], ids: &[Uuid]) -> bool {
    ids.iter().all(|id| held.iter().any(|one| one.id == *id))
}

/// A broker's own property only names customers that the broker brought. Asked with the property locked, and
/// only of who enters: `ids` is a whole list, and `held` the ones that are not there yet.
pub fn refuse_brought_by_another(
    writer: &Writer<'_>,
    held: &[HeldCustomer],
    (field, ids): (&str, &[Uuid]),
    message: &str,
) -> Result<(), UseCaseError> {
    let Some(listing) = &writer.listing else {
        return Ok(());
    };
    let is_refused =
        |one: &HeldCustomer| ids.contains(&one.id) && one.brought_by != listing.captor_member_id;
    match listing.belongs_to == BelongsTo::Captor && held.iter().any(is_refused) {
        true => Err(UseCaseError::validation(field, message)),
        false => Ok(()),
    }
}
