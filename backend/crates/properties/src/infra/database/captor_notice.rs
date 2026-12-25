use serde_json::json;
use shared_kernel::{OutboxEvent, PROPERTY_CAPTOR_TOLD, UseCaseError, outbox};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::application::scope::Writer;
use crate::enterprise::value_objects::{BelongsTo, Section};

/// What the captor reads of a change: the name of what changed, never a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Told {
    Data,
    Price,
    Status,
    RegistryNumber,
    Photos,
    Files,
    Authorization,
    Rental,
}

impl Told {
    pub(super) fn of(section: Section) -> Self {
        match section {
            Section::Prices => Self::Price,
            _ => Self::Data,
        }
    }

    fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::Data => "data",
            Self::Price => "price",
            // The kind of its own notice says it.
            Self::Status => return None,
            Self::RegistryNumber => "registry_number",
            Self::Photos => "photos",
            Self::Files => "files",
            Self::Authorization => "authorization",
            Self::Rental => "rental",
        })
    }
}

/// Tells the captor of a broker's own property what another person changed in it. The caller has locked the
/// property by the write door, which refuses unless `writer.listing` is the one of the locked row.
pub(super) async fn tell_captor(
    conn: &mut PgConnection,
    writer: &Writer<'_>,
    property_id: Uuid,
    changed: &[Told],
) -> Result<(), UseCaseError> {
    let listing = writer.listing.as_ref();
    let own = listing.filter(|listing| listing.belongs_to == BelongsTo::Captor);
    let captor = own.and_then(|listing| listing.captor_member_id);
    let (Some(captor), Some(actor)) = (captor, writer.actor.agency_member_id()) else {
        return Ok(());
    };
    if captor == actor {
        return Ok(());
    }
    let (statuses, sections): (Vec<Told>, Vec<Told>) =
        changed.iter().partition(|told| **told == Told::Status);
    for (kind, told) in [
        ("property_status_changed", statuses),
        ("property_edited", sections),
    ] {
        if told.is_empty() {
            continue;
        }
        let mut names: Vec<&str> = told.into_iter().filter_map(Told::name).collect();
        names.sort_unstable();
        names.dedup();
        let payload = json!({
            "property_id": property_id,
            "captor_member_id": captor,
            "actor_member_id": actor,
            "kind": kind,
            "sections": names,
        });
        let event = OutboxEvent::new(writer.actor.workspace_id(), PROPERTY_CAPTOR_TOLD, payload);
        outbox::publish(&mut *conn, &event).await?;
    }
    Ok(())
}
