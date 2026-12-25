use std::collections::HashSet;

use serde::Deserialize;
use shared_kernel::{Encryption, OutboxEvent, UseCaseError};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::contacts::STILL_STORED;
use crate::application::repositories::traits::ExportedPreviousContact;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, ContactData, OwnerNoticeKind, PreviousContact};
use crate::enterprise::value_objects::Email;

#[derive(Default)]
pub struct Notice<'a> {
    pub deal_id: Option<Uuid>,
    pub fields: &'a [String],
    pub removed_user_ids: &'a [Uuid],
    pub previous: Option<(&'a Encryption, PreviousContact)>,
}

/// Who brought the contact of a row of `customers.contacts`, but not `actor` nor who left.
fn is_told(actor: &str) -> String {
    format!(
        "{STILL_STORED} AND owner_member_id <> {actor} \
         AND NOT EXISTS (SELECT 1 FROM customers.departures gone WHERE gone.member_id = owner_member_id)"
    )
}

fn context(notice_id: Uuid) -> String {
    format!("customers.owner_notice:{notice_id}")
}

/// Tells who brought the contact, unless they are the one acting or left the agency. Says whether
/// somebody was told.
pub async fn tell_owner(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
    kind: OwnerNoticeKind,
    notice: Notice<'_>,
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let Some(actor) = scope.agency_member_id() else {
        return Ok(false);
    };
    let id = Uuid::now_v7();
    let previous = notice
        .previous
        .filter(|(_, previous)| *previous != PreviousContact::default())
        .map(|(encryption, previous)| {
            let text = serde_json::to_string(&previous)
                .map_err(|error| UseCaseError::Internal(error.to_string()))?;
            encryption.encrypt(&context(id), &text)
        })
        .transpose()?;
    let is_told = is_told("$6");
    let told = sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO customers.owner_notices (id, workspace_id, member_id, contact_id, deal_id, kind, \
         actor_member_id, fields, removed_user_ids, previous_value, occurred_at) \
         SELECT $1, workspace_id, owner_member_id, id, $4, $5, $6, $7, $8, $9, $10 \
         FROM customers.contacts WHERE workspace_id = $2 AND id = $3 AND {is_told}"
    )))
    .bind(id)
    .bind(scope.workspace_id())
    .bind(contact_id)
    .bind(notice.deal_id)
    .bind(kind.as_str())
    .bind(actor)
    .bind(notice.fields)
    .bind(notice.removed_user_ids)
    .bind(previous)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(told.rows_affected() > 0)
}

/// The same notice, with no detail, about many contacts. Returns the ones whose owner was told.
pub async fn tell_owners(
    conn: &mut PgConnection,
    scope: Scope,
    contact_ids: &[Uuid],
    kind: OwnerNoticeKind,
    now: OffsetDateTime,
) -> Result<HashSet<Uuid>, UseCaseError> {
    let Some(actor) = scope.agency_member_id() else {
        return Ok(HashSet::new());
    };
    let ids: Vec<Uuid> = contact_ids.iter().map(|_| Uuid::now_v7()).collect();
    let is_told = is_told("$5");
    let told: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "INSERT INTO customers.owner_notices (id, workspace_id, member_id, contact_id, kind, \
         actor_member_id, occurred_at) SELECT notice_id, workspace_id, owner_member_id, id, $4, $5, $6 \
         FROM unnest($2::uuid[], $3::uuid[]) AS about (notice_id, about_id) \
         JOIN customers.contacts ON id = about_id WHERE workspace_id = $1 AND {is_told} \
         RETURNING contact_id"
    )))
    .bind(scope.workspace_id())
    .bind(ids)
    .bind(contact_ids)
    .bind(kind.as_str())
    .bind(actor)
    .bind(now)
    .fetch_all(conn)
    .await?;
    Ok(told.into_iter().collect())
}

/// About a request: the broker of it, who may not be the owner of the contact. What cancels it
/// alone names nobody, as in the history: the name would tell the cause.
pub async fn tell_broker(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
    broker_member_id: Uuid,
    (kind, is_automatic): (OwnerNoticeKind, bool),
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let Some(actor) = scope
        .agency_member_id()
        .filter(|actor| *actor != broker_member_id)
    else {
        return Ok(());
    };
    let about = (kind, (!is_automatic).then_some(actor));
    tell_member(
        conn,
        scope.workspace_id(),
        contact_id,
        broker_member_id,
        about,
        now,
    )
    .await
}

/// The caller never tells somebody about what they did themselves.
pub async fn tell_member(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    member_id: Uuid,
    (kind, actor): (OwnerNoticeKind, Option<Uuid>),
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.owner_notices (id, workspace_id, member_id, contact_id, kind, \
         actor_member_id, occurred_at) SELECT $1, $2, $3, $4, $5, $6, $7 \
         WHERE NOT EXISTS (SELECT 1 FROM customers.departures gone WHERE gone.member_id = $3)",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(member_id)
    .bind(contact_id)
    .bind(kind.as_str())
    .bind(actor)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// What another module tells the captor of a property. No value goes in it.
#[derive(Deserialize)]
pub struct CaptorTold {
    property_id: Uuid,
    captor_member_id: Uuid,
    actor_member_id: Uuid,
    kind: String,
    sections: Vec<String>,
}

/// The id of the event is the one of the notice, so the same event told again changes nothing. One that comes
/// while the notice of the day was not seen adds its sections to it, and its time, and the e-mail of the next day tells of it.
pub async fn tell_captor(
    conn: &mut PgConnection,
    event: &OutboxEvent,
    told: &CaptorTold,
) -> Result<(), UseCaseError> {
    // shortcut: an event that was added to a seen notice, told again, is a second notice. It only happens when
    // the queue fails to say that it delivered.
    sqlx::query(
        "INSERT INTO customers.owner_notices AS notice (id, workspace_id, member_id, property_id, kind, \
         actor_member_id, fields, occurred_at) SELECT $1, $2, $3, $4, $5, $6, $7, $8 \
         WHERE NOT EXISTS (SELECT 1 FROM customers.departures gone WHERE gone.member_id = $3) \
         AND NOT EXISTS (SELECT 1 FROM customers.owner_notices WHERE id = $1) \
         ON CONFLICT (workspace_id, property_id, member_id, actor_member_id, kind, \
         ((occurred_at AT TIME ZONE 'America/Sao_Paulo')::date)) \
         WHERE property_id IS NOT NULL AND seen_at IS NULL DO UPDATE SET fields = \
         ARRAY(SELECT DISTINCT unnest(notice.fields || excluded.fields) ORDER BY 1), \
         occurred_at = greatest(notice.occurred_at, excluded.occurred_at), emailed_on = NULL",
    )
    .bind(event.id)
    .bind(event.workspace_id)
    .bind(told.captor_member_id)
    .bind(told.property_id)
    .bind(&told.kind)
    .bind(told.actor_member_id)
    .bind(&told.sections)
    .bind(event.occurred_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// What `after` no longer has. The first record that differs wins.
pub fn lost<const N: usize>(from: [&Contact; N], after: &Contact) -> PreviousContact {
    let lost = |value: fn(&ContactData) -> Option<&str>| {
        from.iter()
            .map(|contact| value(contact.data()))
            .find(|old| old.is_some() && *old != value(after.data()))
            .flatten()
            .map(String::from)
    };
    PreviousContact {
        name: lost(|data| Some(&data.name)),
        whatsapp: lost(|data| Some(data.whatsapp.as_e164())),
        email: lost(|data| data.email.as_ref().map(Email::address)),
    }
}

pub fn readable(
    encryption: &Encryption,
    notice_id: Uuid,
    value: &[u8],
) -> Result<PreviousContact, UseCaseError> {
    let text = encryption.decrypt(&context(notice_id), value)?;
    serde_json::from_str(&text)
        .map_err(|_| UseCaseError::Internal("an old value of a notice is not readable".into()))
}

pub async fn erase_previous(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.owner_notices SET previous_value = NULL \
         WHERE workspace_id = $1 AND contact_id = $2 AND previous_value IS NOT NULL",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn list_previous(
    conn: &mut PgConnection,
    encryption: &Encryption,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<ExportedPreviousContact>, UseCaseError> {
    let rows: Vec<(Uuid, Vec<u8>, OffsetDateTime)> = sqlx::query_as(
        "SELECT id, previous_value, occurred_at FROM customers.owner_notices \
         WHERE workspace_id = $1 AND contact_id = $2 AND previous_value IS NOT NULL \
         ORDER BY occurred_at, id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|(id, value, replaced_at)| {
            Ok(ExportedPreviousContact {
                previous: readable(encryption, id, &value)?,
                replaced_at,
            })
        })
        .collect()
}
