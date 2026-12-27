use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, Channel, Encryption, UseCaseError, outbox};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::arrival::opened;
use super::sealed;
use crate::application::audit::referral_event;
use crate::application::repositories::traits::{Departed, ReferralChange, ReferralStep};

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct PackagedReferral {
    recorded_at: OffsetDateTime,
    note: Option<String>,
    invalidated_at: Option<OffsetDateTime>,
    invalid_reason: Option<String>,
}

#[derive(sqlx::FromRow)]
struct RecordedReferral {
    contact_id: Uuid,
    referrer_id: Uuid,
    #[sqlx(flatten)]
    content: PackagedReferral,
}

fn context(departure_id: Uuid, contact_id: Uuid) -> String {
    format!("customers.departure_referral:{departure_id}:{contact_id}")
}

/// Only between two customers of who leaves, and only what nobody else wrote (criterion 18). The caller holds them.
pub async fn insert(
    conn: &mut PgConnection,
    encryption: &Encryption,
    (workspace_id, departure_id): (Uuid, Uuid),
    broker: Uuid,
    mine: &[Uuid],
) -> Result<(), UseCaseError> {
    let recorded: Vec<RecordedReferral> = sqlx::query_as(
        "SELECT contact_id, referrer_id, recorded_at, note, invalidated_at, invalid_reason \
         FROM customers.referrals WHERE workspace_id = $1 AND recorded_by_user_id = $2 AND NOT has_other_author \
         AND contact_id = ANY ($3) AND referrer_id = ANY ($3)",
    )
    .bind(workspace_id)
    .bind(broker)
    .bind(mine)
    .fetch_all(&mut *conn)
    .await?;
    let (mut contact_ids, mut referrer_ids, mut contents) = (Vec::new(), Vec::new(), Vec::new());
    for referral in recorded {
        let context = context(departure_id, referral.contact_id);
        contact_ids.push(referral.contact_id);
        referrer_ids.push(referral.referrer_id);
        contents.push(sealed(encryption, &context, &referral.content)?);
    }
    sqlx::query(
        "INSERT INTO customers.departure_referrals (workspace_id, departure_id, contact_id, referrer_id, content) \
         SELECT $1, $2, * FROM unnest($3::uuid[], $4::uuid[], $5::bytea[])",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(contact_ids)
    .bind(referrer_ids)
    .bind(contents)
    .execute(conn)
    .await?;
    Ok(())
}

/// The referrals `l` of the customer $2 of the agency $1, in the departure $3, whose other customer already arrived
/// in the account $4, as `c`.
pub const OTHER_THERE: &str = "FROM customers.departure_referrals l \
     JOIN customers.departure_packages k ON k.departure_id = l.departure_id \
     AND k.contact_id = CASE WHEN l.contact_id = $2 THEN l.referrer_id ELSE l.contact_id END \
     JOIN customers.arrivals a ON a.workspace_id = $4 AND a.package_id = k.id \
     JOIN customers.contacts own ON own.workspace_id = $4 AND own.id = a.contact_id \
     JOIN customers.contacts c ON c.workspace_id = $4 AND c.id = coalesce(own.merged_into_id, own.id) \
     WHERE l.workspace_id = $1 AND l.departure_id = $3 AND $2 IN (l.contact_id, l.referrer_id)";

/// Two customers of one referral may arrive at the same time, or one arrive while the agency erases its copy of the
/// other, and neither would see what the other did. The caller holds the customer of the agency.
pub async fn hold(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('customers.departure_referrals:' || departure_id::text, 0)) \
         FROM customers.departure_referrals WHERE workspace_id = $1 AND $2 IN (contact_id, referrer_id)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct WaitingReferral {
    contact_id: Uuid,
    content: Vec<u8>,
    other_id: Uuid,
}

/// The second of the two to arrive brings it. Who was erased or removed there has none, and who already has another
/// one there keeps it.
pub async fn arrive(
    conn: &mut PgConnection,
    encryption: &Encryption,
    departed: Departed,
    (workspace_id, broker): (Uuid, Uuid),
    arrived_as: Uuid,
) -> Result<(), UseCaseError> {
    let waiting: Vec<WaitingReferral> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT l.contact_id, l.content, c.id AS other_id {OTHER_THERE} AND c.deleted_at IS NULL \
         ORDER BY c.id, l.contact_id FOR SHARE OF c"
    )))
    .bind(departed.workspace_id)
    .bind(departed.contact_id)
    .bind(departed.departure_id)
    .bind(workspace_id)
    .fetch_all(&mut *conn)
    .await?;
    let actor = Actor::new(Uuid::nil(), workspace_id, Vec::new(), Channel::System);
    for one in waiting {
        let context = context(departed.departure_id, one.contact_id);
        let referral: PackagedReferral = opened(encryption, &context, &one.content)?;
        let (contact_id, referrer_id) = if one.contact_id == departed.contact_id {
            (arrived_as, one.other_id)
        } else {
            (one.other_id, arrived_as)
        };
        let recorded = sqlx::query(
            "INSERT INTO customers.referrals (workspace_id, contact_id, referrer_id, note, recorded_at, \
             recorded_by_user_id, invalidated_at, invalid_reason) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             ON CONFLICT (workspace_id, contact_id) DO NOTHING",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .bind(referrer_id)
        .bind(referral.note)
        .bind(referral.recorded_at)
        .bind(broker)
        .bind(referral.invalidated_at)
        .bind(referral.invalid_reason)
        .execute(&mut *conn)
        .await?;
        if recorded.rows_affected() == 0 {
            continue;
        }
        let change = ReferralChange {
            contact_id,
            step: ReferralStep::Recorded,
            previous_referrer_id: None,
            referrer_id: Some(referrer_id),
        };
        outbox::publish(conn, &referral_event(&actor, change)?).await?;
    }
    Ok(())
}

/// After the package was marked as arrived. An original erased after both arrived takes the row. One erased before
/// could not, and the other may stay for years because of a closed deal, so the row goes here.
pub async fn end(conn: &mut PgConnection, departed: Departed) -> Result<(), UseCaseError> {
    sqlx::query(
        "DELETE FROM customers.departure_referrals l WHERE l.workspace_id = $1 AND l.departure_id = $2 \
         AND $3 IN (l.contact_id, l.referrer_id) AND (SELECT count(k.arrived_at) = 2 \
         AND count(c.anonymized_at) > 0 FROM customers.departure_packages k \
         JOIN customers.contacts c ON c.workspace_id = k.workspace_id AND c.id = k.contact_id \
         WHERE k.departure_id = l.departure_id AND k.contact_id IN (l.contact_id, l.referrer_id))",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .execute(conn)
    .await?;
    Ok(())
}
