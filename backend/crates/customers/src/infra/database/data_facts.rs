use serde_json::Value;
use shared_kernel::{Encryption, UseCaseError, clock};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_ownership_request_repository::{COLUMNS, RequestRow};
use super::{departure_hold, stored};
use crate::application::repositories::traits::{
    ContactOrigin, KeptValue, OpenOwnershipRequest, RepeatedContact,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, DataBlock, OwnershipRequest};
use crate::enterprise::value_objects::Ownership;

const EMPTIED: &str =
    "Quem trouxe este cliente preencheu este dado. Só essa pessoa pode apagar; você pode corrigir.";
const DISCARDED: &str = "Unir apagaria um dado preenchido por quem trouxe o cliente. Só essa pessoa pode unir estes cadastros.";
const OTHER_OWNER: &str = "Só dá para unir cadastros trazidos pela mesma pessoa, ou os dois da imobiliária. Mantenha os dois.";

fn context(contact_id: Uuid, block: DataBlock) -> String {
    format!("customers.kept_value:{contact_id}:{}", block.as_str())
}

pub fn encrypted(
    encryption: &Encryption,
    contact_id: Uuid,
    block: DataBlock,
    value: &Value,
) -> Result<Vec<u8>, UseCaseError> {
    encryption.encrypt(&context(contact_id, block), &value.to_string())
}

pub fn decrypted(
    encryption: &Encryption,
    contact_id: Uuid,
    block: DataBlock,
    value: &[u8],
) -> Result<Value, UseCaseError> {
    let text = encryption.decrypt(&context(contact_id, block), value)?;
    serde_json::from_str(&text)
        .map_err(|_| UseCaseError::Internal("a kept value of a contact is not readable".into()))
}

async fn owner_of(
    conn: &mut PgConnection,
    contact: &Contact,
) -> Result<Option<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT owner_member_id FROM customers.contacts WHERE workspace_id = $1 AND id = $2",
    )
    .bind(contact.workspace_id())
    .bind(contact.id())
    .fetch_one(conn)
    .await?)
}

pub async fn record(
    conn: &mut PgConnection,
    contact: &Contact,
    block: DataBlock,
    member_id: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.contact_data_facts (workspace_id, contact_id, block, member_id, recorded_at) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (contact_id, block, member_id) \
         DO UPDATE SET recorded_at = $5, replaced_at = NULL, kept_value = NULL",
    )
    .bind(contact.workspace_id())
    .bind(contact.id())
    .bind(block.as_str())
    .bind(member_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn record_new(
    conn: &mut PgConnection,
    contact: &Contact,
    member_id: Uuid,
) -> Result<(), UseCaseError> {
    let now = clock::now();
    for block in DataBlock::ALL {
        if block.value_in(contact.data()).is_some() {
            record(conn, contact, block, member_id, now).await?;
        }
    }
    Ok(())
}

pub async fn record_changes(
    conn: &mut PgConnection,
    encryption: &Encryption,
    member_id: Uuid,
    before: &Contact,
    after: &Contact,
) -> Result<(), UseCaseError> {
    let changed: Vec<_> = DataBlock::ALL
        .into_iter()
        .map(|block| {
            (
                block,
                block.value_in(before.data()),
                block.value_in(after.data()),
            )
        })
        .filter(|(_, old, new)| old != new)
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    let owner = owner_of(conn, after).await?;
    let now = clock::now();
    for (block, old, new) in changed {
        // An e-mail may be emptied by anyone: who brought the customer keeps their last value.
        if new.is_none() && !(block.always_goes() && owner != Some(member_id)) {
            empty(
                conn,
                after,
                block,
                owner.filter(|owner| *owner != member_id),
            )
            .await?;
            continue;
        }
        if let Some(old) = old {
            sqlx::query(
                "UPDATE customers.contact_data_facts SET replaced_at = $5, \
                 kept_value = CASE WHEN member_id = $6 THEN $7 END \
                 WHERE workspace_id = $1 AND contact_id = $2 AND block = $3 AND member_id <> $4 \
                 AND replaced_at IS NULL",
            )
            .bind(after.workspace_id())
            .bind(after.id())
            .bind(block.as_str())
            .bind(member_id)
            .bind(now)
            .bind(owner)
            .bind(encrypted(encryption, after.id(), block, &old)?)
            .execute(&mut *conn)
            .await?;
        }
        if new.is_some() {
            record(conn, after, block, member_id, now).await?;
        }
    }
    Ok(())
}

async fn empty(
    conn: &mut PgConnection,
    contact: &Contact,
    block: DataBlock,
    other_owner: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let members: Vec<Uuid> = sqlx::query_scalar(
        "DELETE FROM customers.contact_data_facts \
         WHERE workspace_id = $1 AND contact_id = $2 AND block = $3 RETURNING member_id",
    )
    .bind(contact.workspace_id())
    .bind(contact.id())
    .bind(block.as_str())
    .fetch_all(conn)
    .await?;
    if other_owner.is_some_and(|owner| members.contains(&owner)) {
        return Err(UseCaseError::Refused(EMPTIED.into()));
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct FactRow {
    contact_id: Uuid,
    block: String,
    member_id: Uuid,
    recorded_at: OffsetDateTime,
    replaced_at: Option<OffsetDateTime>,
    kept_value: Option<Vec<u8>>,
}

pub async fn owner_of_pair(
    conn: &mut PgConnection,
    scope: Scope,
    [one, other]: [&Contact; 2],
) -> Result<Option<Uuid>, UseCaseError> {
    let Some(member_id) = scope.agency_member_id() else {
        return Ok(None);
    };
    let owner = owner_of(conn, one).await?;
    if owner != owner_of(conn, other).await? {
        return Err(UseCaseError::Refused(OTHER_OWNER.into()));
    }
    if scope.only_member().is_some() && owner != Some(member_id) {
        return Err(UseCaseError::Forbidden);
    }
    Ok(owner)
}

pub async fn merge(
    conn: &mut PgConnection,
    encryption: &Encryption,
    scope: Scope,
    [before, after, removed]: [&Contact; 3],
) -> Result<(), UseCaseError> {
    let Some(member_id) = scope.agency_member_id() else {
        return Ok(());
    };
    let owner = owner_of_pair(conn, scope, [before, removed]).await?;
    let facts: Vec<FactRow> = sqlx::query_as(
        "SELECT contact_id, block, member_id, recorded_at, replaced_at, kept_value \
         FROM customers.contact_data_facts WHERE workspace_id = $1 AND contact_id = ANY ($2)",
    )
    .bind(before.workspace_id())
    .bind([before.id(), removed.id()])
    .fetch_all(&mut *conn)
    .await?;
    let mut moved = Vec::new();
    let mut replaced = Vec::new();
    for fact in facts {
        let block = stored("contact_data_facts.block", DataBlock::parse(&fact.block))?;
        let [own, merged, other] =
            [before, after, removed].map(|contact| block.value_in(contact.data()));
        let is_own = fact.contact_id == before.id();
        let (source, opposite) = if is_own { (own, other) } else { (other, own) };
        if merged != source && merged == opposite {
            if !block.always_goes() && owner == Some(fact.member_id) && owner != Some(member_id) {
                return Err(UseCaseError::Refused(DISCARDED.into()));
            }
            if is_own {
                replaced.push(block.as_str());
            }
        } else if !is_own {
            moved.push((block, fact));
        }
    }
    sqlx::query(
        "DELETE FROM customers.contact_data_facts \
         WHERE workspace_id = $1 AND contact_id = $2 AND block = ANY ($3)",
    )
    .bind(before.workspace_id())
    .bind(before.id())
    .bind(replaced)
    .execute(&mut *conn)
    .await?;
    for (block, fact) in moved {
        let kept_value = fact
            .kept_value
            .map(|value| decrypted(encryption, removed.id(), block, &value))
            .transpose()?
            .map(|value| encrypted(encryption, before.id(), block, &value))
            .transpose()?;
        sqlx::query(
            "INSERT INTO customers.contact_data_facts AS own (workspace_id, contact_id, block, member_id, \
             recorded_at, replaced_at, kept_value) VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (contact_id, block, member_id) DO UPDATE SET recorded_at = excluded.recorded_at, \
             replaced_at = NULL, kept_value = NULL \
             WHERE own.replaced_at IS NOT NULL AND excluded.replaced_at IS NULL",
        )
        .bind(before.workspace_id())
        .bind(before.id())
        .bind(block.as_str())
        .bind(fact.member_id)
        .bind(fact.recorded_at)
        .bind(fact.replaced_at)
        .bind(kept_value)
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query(
        "DELETE FROM customers.contact_data_facts WHERE workspace_id = $1 AND contact_id = $2",
    )
    .bind(before.workspace_id())
    .bind(removed.id())
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn list_kept(
    conn: &mut PgConnection,
    encryption: &Encryption,
    contact: &Contact,
) -> Result<Vec<KeptValue>, UseCaseError> {
    let (workspace_id, contact_id) = (contact.workspace_id(), contact.id());
    let rows: Vec<(String, Vec<u8>, OffsetDateTime)> = sqlx::query_as(
        "SELECT block, kept_value, replaced_at FROM customers.contact_data_facts \
         WHERE workspace_id = $1 AND contact_id = $2 AND kept_value IS NOT NULL ORDER BY block",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut kept = rows
        .into_iter()
        .map(|(block, value, replaced_at)| {
            let block = stored("contact_data_facts.block", DataBlock::parse(&block))?;
            Ok(KeptValue {
                block,
                value: decrypted(encryption, contact_id, block, &value)?,
                replaced_at: Some(replaced_at),
            })
        })
        .collect::<Result<Vec<_>, UseCaseError>>()?;
    // Of a held customer, and kept for as long as the hold lasts.
    let held: Vec<(String, Vec<u8>, Option<OffsetDateTime>)> = sqlx::query_as(
        "SELECT l.block, l.value, f.replaced_at FROM customers.departure_fields l \
         JOIN customers.departures d ON d.workspace_id = l.workspace_id AND d.id = l.departure_id \
         LEFT JOIN customers.contact_data_facts f ON f.workspace_id = l.workspace_id \
         AND f.contact_id = l.contact_id AND f.block = l.block AND f.member_id = d.member_id \
         WHERE l.workspace_id = $1 AND l.contact_id = $2 AND l.value IS NOT NULL ORDER BY l.block",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    for (block, value, replaced_at) in held {
        let block = stored("departure_fields.block", DataBlock::parse(&block))?;
        let value = decrypted(encryption, contact_id, block, &value)?;
        let is_listed = kept
            .iter()
            .any(|other| other.block == block && other.value == value);
        if !is_listed && block.value_in(contact.data()).as_ref() != Some(&value) {
            kept.push(KeptValue {
                block,
                value,
                replaced_at,
            });
        }
    }
    Ok(kept)
}

pub async fn find_kept(
    conn: &mut PgConnection,
    encryption: &Encryption,
    contact: &Contact,
    block: DataBlock,
    member_id: Uuid,
) -> Result<Option<Value>, UseCaseError> {
    let value: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT kept_value FROM customers.contact_data_facts WHERE workspace_id = $1 \
         AND contact_id = $2 AND block = $3 AND member_id = $4 AND kept_value IS NOT NULL",
    )
    .bind(contact.workspace_id())
    .bind(contact.id())
    .bind(block.as_str())
    .bind(member_id)
    .fetch_optional(conn)
    .await?;
    value
        .map(|value| decrypted(encryption, contact.id(), block, &value))
        .transpose()
}

pub async fn erase_kept_before(
    conn: &mut PgConnection,
    limit: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.contact_data_facts SET kept_value = NULL \
         WHERE kept_value IS NOT NULL AND replaced_at < $1",
    )
    .bind(limit)
    .execute(conn)
    .await?;
    Ok(())
}

async fn open_request_of(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
) -> Result<Option<OpenOwnershipRequest>, UseCaseError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM customers.ownership_requests r \
         WHERE r.workspace_id = $1 AND r.contact_id = $2 AND r.status = 'open'"
    );
    let row: Option<RequestRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(contact_id)
        .fetch_optional(conn)
        .await?;
    let Some((row, who)) = row.zip(scope.agency_member()) else {
        return Ok(None);
    };
    let request = OwnershipRequest::try_from(row)?;
    let change = request.change;
    Ok(change.is_seen_by(who).then_some(OpenOwnershipRequest {
        id: request.id,
        to: change.to,
        requested_by: change.requested_by,
        reason: request.reason,
        created_at: request.created_at,
        can_answer: change.can_answer(who),
        can_cancel: change.can_cancel(who),
    }))
}

pub async fn origin_of(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
) -> Result<Option<ContactOrigin>, UseCaseError> {
    let Some(member_id) = scope.agency_member_id() else {
        return Ok(None);
    };
    let row: Option<(String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT ownership, owner_member_id, assignee_member_id FROM customers.contacts \
         WHERE workspace_id = $1 AND id = $2 AND ownership IS NOT NULL",
    )
    .bind(scope.workspace_id())
    .bind(contact_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((ownership, owner_member_id, assignee_member_id)) = row else {
        return Ok(None);
    };
    let changed: Vec<(String, OffsetDateTime)> = sqlx::query_as(
        "SELECT block, replaced_at FROM customers.contact_data_facts \
         WHERE workspace_id = $1 AND contact_id = $2 AND member_id = $3 AND kept_value IS NOT NULL \
         ORDER BY block",
    )
    .bind(scope.workspace_id())
    .bind(contact_id)
    .bind(member_id)
    .fetch_all(&mut *conn)
    .await?;
    let open_request = open_request_of(conn, scope, contact_id).await?;
    let hold = departure_hold::of_contact(conn, scope.workspace_id(), contact_id).await?;
    let repeated = if scope.only_member().is_none() {
        let rows: Vec<(Uuid, String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT other.id, other.name, other.owner_member_id, other.assignee_member_id FROM customers.contacts own \
             JOIN customers.contacts other ON other.workspace_id = own.workspace_id \
             AND other.document = own.document AND other.id <> own.id \
             WHERE own.workspace_id = $1 AND own.id = $2 AND other.deleted_at IS NULL \
             AND other.transferred_at IS NULL ORDER BY other.created_at, other.id LIMIT 20",
        )
        .bind(scope.workspace_id())
        .bind(contact_id)
        .fetch_all(conn)
        .await?;
        let repeated = rows
            .into_iter()
            .map(
                |(id, name, owner_member_id, assignee_member_id)| RepeatedContact {
                    assignee_member_id,
                    id,
                    name,
                    owner_member_id,
                },
            );
        Some(repeated.collect())
    } else {
        None
    };
    Ok(Some(ContactOrigin {
        repeated,
        open_request,
        hold,
        ownership: stored("contacts.ownership", Ownership::parse(&ownership))?,
        owner_member_id,
        assignee_member_id,
        changed_by_others: changed
            .into_iter()
            .map(|(block, at)| {
                let block = stored("contact_data_facts.block", DataBlock::parse(&block))?;
                Ok((block, at))
            })
            .collect::<Result<_, UseCaseError>>()?,
    }))
}
