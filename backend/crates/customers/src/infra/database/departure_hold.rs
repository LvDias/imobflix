use shared_kernel::{Actor, OutboxEvent, UseCaseError, clock, outbox};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::departure_requests;
use super::owned_properties::OwnedProperties;
use crate::application::audit::{ContactAtDeparture, contact_departed, hold_ended};
use crate::application::queries::DealHold;
use crate::application::repositories::traits::HoldTakes;
use crate::enterprise::entities::Deal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldEnd {
    Closed,
    Lost,
    Released,
    Expired,
}

impl HoldEnd {
    fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Lost => "lost",
            Self::Released => "released",
            Self::Expired => "expired",
        }
    }
}

type Listed = (Uuid, Vec<String>, Vec<Uuid>, Vec<Uuid>);

/// Who else `hold_customers` takes, besides the ones of a held deal.
#[derive(Default)]
pub struct Held<'a> {
    /// The ones in the deal, held or not: a closing or a reopening reads their requests to be erased.
    pub parties: bool,
    /// The owners of its property, who may not be in the deal. On reopening, the ones its closing recorded.
    pub owner_ids: &'a [Uuid],
}

/// The customers a held deal may let go and the ones in it, before the stages and the deal, as in
/// every other write. All in this one query, in the order of their ids: a second one, or one after
/// the deal, may end in a deadlock. Without a hold, and with nothing in `with`, it takes no lock.
pub async fn hold_customers(
    conn: &mut PgConnection,
    (workspace_id, deal_id): (Uuid, Uuid),
    with: Held<'_>,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "WITH holding AS (SELECT departure_id FROM customers.departure_deals \
         WHERE workspace_id = $1 AND deal_id = $2 AND status = 'held') \
         SELECT FROM customers.contacts WHERE workspace_id = $1 AND id IN ( \
         SELECT l.contact_id FROM customers.departure_contacts l JOIN holding USING (departure_id) \
         WHERE l.left_at IS NULL \
         UNION ALL SELECT contact_id FROM customers.deal_parties \
         WHERE workspace_id = $1 AND deal_id = $2 AND ($3 OR EXISTS (SELECT FROM holding)) \
         UNION ALL SELECT unnest($4::uuid[])) ORDER BY id FOR NO KEY UPDATE",
    )
    .bind(workspace_id)
    .bind(deal_id)
    .bind(with.parties)
    .bind(with.owner_ids)
    .execute(conn)
    .await?;
    Ok(())
}

/// The deal of a customer of the broker closes only until the last day, whether the routine already ran or not.
pub async fn refuse_after_the_term(
    conn: &mut PgConnection,
    (workspace_id, deal_id): (Uuid, Uuid),
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let is_over: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_deals WHERE workspace_id = $1 AND deal_id = $2 \
         AND status = 'held' AND follows_the_broker AND held_until < $3)",
    )
    .bind(workspace_id)
    .bind(deal_id)
    .bind(clock::business_date(now))
    .fetch_one(conn)
    .await?;
    if is_over {
        return Err(UseCaseError::Refused(
            "O prazo da retenção terminou, e este negócio não pode mais ser fechado.".into(),
        ));
    }
    Ok(())
}

/// Of a customer `l` and a deal `$2`: no other deal of the same departure holds them, and there is
/// still somebody to go.
const NOTHING_ELSE_HOLDS: &str = "l.left_at IS NULL \
     AND EXISTS (SELECT FROM customers.contacts c WHERE c.workspace_id = l.workspace_id \
     AND c.id = l.contact_id AND c.anonymized_at IS NULL) \
     AND NOT EXISTS (SELECT FROM customers.departure_deals h JOIN customers.deal_parties p \
     ON p.workspace_id = h.workspace_id AND p.deal_id = h.deal_id \
     WHERE h.departure_id = l.departure_id AND h.status = 'held' AND h.deal_id <> $2 \
     AND p.contact_id = l.contact_id)";

/// Whom this departure still holds, but for the deal $2: no property with one of them leaves.
async fn held_by_another(
    conn: &mut PgConnection,
    (workspace_id, deal_id): (Uuid, Uuid),
    departure_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT l.contact_id FROM customers.departure_contacts l JOIN customers.contacts c \
         ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
         WHERE l.workspace_id = $1 AND l.departure_id = $3 AND l.left_at IS NULL AND c.anonymized_at IS NULL \
         AND NOT ({NOTHING_ELSE_HOLDS})"
    )))
    .bind(workspace_id)
    .bind(deal_id)
    .bind(departure_id)
    .fetch_all(conn)
    .await?)
}

/// The departures that hold the deal.
async fn departures_of(
    conn: &mut PgConnection,
    (workspace_id, deal_id): (Uuid, Uuid),
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT departure_id FROM customers.departure_deals \
         WHERE workspace_id = $1 AND deal_id = $2 AND status = 'held' ORDER BY departure_id",
    )
    .bind(workspace_id)
    .bind(deal_id)
    .fetch_all(conn)
    .await?)
}

/// Before anything else locks the property the deal sells, when a hold ends with it. Without a hold it takes no lock.
/// The caller holds the deal.
pub async fn lock_properties(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    deal: (Uuid, Uuid),
    sold: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let departure_ids = departures_of(conn, deal).await?;
    if departure_ids.is_empty() {
        return Ok(());
    }
    properties
        .lock_waiting(conn, deal.0, &departure_ids, sold)
        .await
}

/// Of a held deal `d` and its row `h`: it goes with the customer of the broker, unless it closes.
/// Who was erased during the hold does not go, and a removed deal has nothing to go.
const DEAL_LEAVES: &str = "(h.follows_the_broker AND d.deleted_at IS NULL AND EXISTS ( \
     SELECT FROM customers.departure_contacts l JOIN customers.contacts c \
     ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
     JOIN customers.deal_parties p ON p.workspace_id = l.workspace_id AND p.contact_id = l.contact_id \
     WHERE l.departure_id = h.departure_id AND p.deal_id = h.deal_id AND c.anonymized_at IS NULL))";

pub async fn of_deal(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    deal_id: Uuid,
) -> Result<Option<DealHold>, UseCaseError> {
    let row: Option<(Date, Uuid, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT h.held_until, gone.user_id, bool_or({DEAL_LEAVES}) OVER () \
         FROM customers.departure_deals h JOIN customers.departures gone ON gone.id = h.departure_id \
         JOIN customers.deals d ON d.workspace_id = h.workspace_id AND d.id = h.deal_id \
         WHERE h.workspace_id = $1 AND h.deal_id = $2 AND h.status = 'held' \
         ORDER BY h.held_until, h.departure_id LIMIT 1"
    )))
    .bind(workspace_id)
    .bind(deal_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((until, user_id, deal_leaves)) = row else {
        return Ok(None);
    };
    let leaving: Vec<(Uuid, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT l.contact_id, EXISTS (SELECT FROM customers.deal_parties p \
         WHERE p.workspace_id = $1 AND p.deal_id = $2 AND p.contact_id = l.contact_id) \
         FROM customers.departure_contacts l JOIN customers.departure_deals k ON k.departure_id = l.departure_id \
         WHERE k.workspace_id = $1 AND k.deal_id = $2 AND k.status = 'held' AND {NOTHING_ELSE_HOLDS} \
         ORDER BY l.contact_id"
    )))
    .bind(workspace_id)
    .bind(deal_id)
    .fetch_all(&mut *conn)
    .await?;
    let deal = (workspace_id, deal_id);
    let mut property_leaves = false;
    for departure_id in departures_of(conn, deal).await? {
        let held = held_by_another(conn, deal, departure_id).await?;
        property_leaves |= properties
            .would_waiting_leave(conn, workspace_id, departure_id, &held)
            .await?;
    }
    Ok(Some(DealHold {
        until,
        user_id,
        deal_leaves,
        property_leaves,
        customer_leaves: !leaving.is_empty(),
        leaves_outside_deal: leaving.iter().any(|(_, is_in_the_deal)| !is_in_the_deal),
        leaving_contact_ids: leaving
            .into_iter()
            .filter_map(|(id, is_in_the_deal)| is_in_the_deal.then_some(id))
            .collect(),
    }))
}

/// The last day, and who left, of a customer who waits in the agency.
pub async fn of_contact(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Option<(Date, Uuid)>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT h.held_until, gone.user_id FROM customers.departure_contacts l \
         JOIN customers.departures gone ON gone.id = l.departure_id \
         JOIN customers.departure_deals h ON h.departure_id = l.departure_id AND h.status = 'held' \
         WHERE l.workspace_id = $1 AND l.contact_id = $2 AND l.left_at IS NULL \
         ORDER BY h.held_until DESC LIMIT 1",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_optional(conn)
    .await?)
}

/// Who is held stays for the deals of that departure only. Call it with the customers locked.
pub async fn refuse_another_deal(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    let is_held: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_contacts \
         WHERE workspace_id = $1 AND contact_id = ANY ($2) AND left_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(contact_ids)
    .fetch_one(conn)
    .await?;
    if is_held {
        return Err(UseCaseError::Refused(
            "Este cliente está retido e não entra em outro negócio.".into(),
        ));
    }
    Ok(())
}

/// The same words with or without an individual account to receive them.
pub fn refuse_unconfirmed(takes: HoldTakes, confirmed: HoldTakes) -> Result<(), UseCaseError> {
    if takes.customer && !confirmed.customer {
        return Err(UseCaseError::validation(
            "confirms_customer_leaves",
            "O cliente sai da imobiliária. Confirme para continuar.",
        ));
    }
    if takes.deal && !confirmed.deal {
        return Err(UseCaseError::validation(
            "confirms_deal_leaves",
            "O negócio sai da imobiliária. Confirme para continuar.",
        ));
    }
    // Who ends it may be a colleague who does not see the property.
    if takes.property && !confirmed.property {
        return Err(UseCaseError::validation(
            "confirms_property_leaves",
            "Um imóvel do corretor também sai da imobiliária. Confirme para continuar.",
        ));
    }
    Ok(())
}

pub async fn is_held(conn: &mut PgConnection, deal: (Uuid, Uuid)) -> Result<bool, UseCaseError> {
    Ok(!departures_of(conn, deal).await?.is_empty())
}

pub async fn refuse_removal(conn: &mut PgConnection, deal: &Deal) -> Result<(), UseCaseError> {
    if is_held(conn, (deal.workspace_id(), deal.id())).await? {
        return Err(UseCaseError::Refused(
            "Este negócio está retido e não pode ser removido. Para encerrar a retenção, marque como perdido ou libere."
                .into(),
        ));
    }
    Ok(())
}

/// The caller took `hold_customers` and then the deal. `departure_id`: only the hold of this one,
/// unless the deal leaves, which ends every other. Nothing happens to a deal that is not held.
pub async fn end(
    conn: &mut PgConnection,
    (actor, properties): (&Actor, &dyn OwnedProperties),
    deal_id: Uuid,
    departure_id: Option<Uuid>,
    how: HoldEnd,
    now: OffsetDateTime,
) -> Result<HoldTakes, UseCaseError> {
    let workspace_id = actor.workspace_id();
    let held: Vec<(Uuid, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT h.departure_id, {DEAL_LEAVES} \
         FROM customers.departure_deals h JOIN customers.deals d \
         ON d.workspace_id = h.workspace_id AND d.id = h.deal_id \
         WHERE h.workspace_id = $1 AND h.deal_id = $2 AND h.status = 'held' \
         ORDER BY h.departure_id FOR UPDATE OF h"
    )))
    .bind(workspace_id)
    .bind(deal_id)
    .fetch_all(&mut *conn)
    .await?;
    let is_ending = |id: Uuid| departure_id.is_none_or(|only| only == id);
    let leaves_with = held
        .iter()
        .find(|(id, follows)| how != HoldEnd::Closed && *follows && is_ending(*id))
        .map(|(id, _)| *id);
    let ending: Vec<Uuid> = held
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| leaves_with.is_some() || is_ending(*id))
        .collect();
    if ending.is_empty() {
        return Ok(HoldTakes::default());
    }
    // A closing already holds them, with the one it sells.
    properties
        .lock_waiting(conn, workspace_id, &ending, None)
        .await?;
    sqlx::query(
        "UPDATE customers.departure_deals SET ended_as = $4, ended_at = $5, status = CASE \
         WHEN $4 = 'closed' THEN 'closed' WHEN departure_id = $6 THEN 'left' ELSE 'stayed' END \
         WHERE workspace_id = $1 AND deal_id = $2 AND departure_id = ANY ($3)",
    )
    .bind(workspace_id)
    .bind(deal_id)
    .bind(&ending)
    .bind(how.as_str())
    .bind(now)
    .bind(leaves_with)
    .execute(&mut *conn)
    .await?;
    if leaves_with.is_some() {
        sqlx::query(
            "UPDATE customers.deals SET transferred_at = $3, version = version + 1, updated_at = $3 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(deal_id)
        .bind(now)
        .execute(&mut *conn)
        .await?;
    }
    let ended = hold_ended(actor, deal_id, &ending, how.as_str())?;
    outbox::publish(&mut *conn, &ended).await?;
    let events = let_customers_go(conn, properties, actor, deal_id, &ending, now).await?;
    outbox::publish_all(&mut *conn, &events).await?;
    // Also when no customer leaves now: the last one held in a property may have been erased meanwhile.
    let mut property = false;
    for departure_id in ending {
        let held = held_by_another(conn, (workspace_id, deal_id), departure_id).await?;
        property |= properties
            .waiting_leave(conn, actor, departure_id, &held, now)
            .await?;
    }
    Ok(HoldTakes {
        deal: leaves_with.is_some(),
        property,
        customer: !events.is_empty(),
    })
}

/// Everyone of these departures whom no deal holds any more.
async fn let_customers_go(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    actor: &Actor,
    deal_id: Uuid,
    departure_ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<Vec<OutboxEvent>, UseCaseError> {
    let workspace_id = actor.workspace_id();
    let going: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "UPDATE customers.departure_contacts l SET left_at = $4 \
         WHERE l.workspace_id = $1 AND l.departure_id = ANY ($3) AND {NOTHING_ELSE_HOLDS} \
         RETURNING l.contact_id"
    )))
    .bind(workspace_id)
    .bind(deal_id)
    .bind(departure_ids)
    .bind(now)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE customers.contacts SET transferred_at = $3, version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(&going)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    departure_requests::customers_left(conn, properties, workspace_id, departure_ids, &going, now)
        .await?;
    let listed: Vec<Listed> = sqlx::query_as(
        "SELECT l.contact_id, \
         ARRAY(SELECT f.block FROM customers.departure_fields f WHERE f.departure_id = l.departure_id \
         AND f.contact_id = l.contact_id ORDER BY f.block), \
         ARRAY(SELECT f.document_id FROM customers.departure_files f WHERE f.departure_id = l.departure_id \
         AND f.contact_id = l.contact_id ORDER BY f.document_id), \
         ARRAY(SELECT h.deal_id FROM customers.departure_deals h JOIN customers.deal_parties p \
         ON p.workspace_id = h.workspace_id AND p.deal_id = h.deal_id WHERE h.departure_id = l.departure_id \
         AND h.status = 'left' AND p.contact_id = l.contact_id ORDER BY h.deal_id) \
         FROM customers.departure_contacts l WHERE l.workspace_id = $1 AND l.departure_id = ANY ($2) \
         AND l.contact_id = ANY ($3) ORDER BY l.contact_id",
    )
    .bind(workspace_id)
    .bind(departure_ids)
    .bind(&going)
    .fetch_all(conn)
    .await?;
    listed
        .iter()
        .map(|(contact_id, fields, document_ids, deal_ids)| {
            let contact = ContactAtDeparture {
                contact_id: *contact_id,
                is_held: false,
                fields: fields.iter().map(String::as_str).collect(),
                document_ids: document_ids.clone(),
                deal_ids: deal_ids.clone(),
            };
            contact_departed(actor, &contact)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::test_support::{insert_contact, insert_deal};

    /// With the first of them taken by another write, nobody after it is held yet: the ones of the
    /// departure, of the deal and of its property wait in one line.
    #[sqlx::test(migrations = "./migrations")]
    async fn a_closing_holds_the_held_the_parties_and_the_owners_in_one_line(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let mut people = Vec::new();
        for name in ["Dono", "Parte", "Retido", "Alheio"] {
            people.push(insert_contact(&pool, workspace_id, name).await);
        }
        let deal = insert_deal(&pool, &[&people[1]]).await;
        let departure_id = Uuid::now_v7();
        for sql in [
            "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
             SELECT $1, $2, $1, $1, $1, now() WHERE num_nonnulls($3, $4) = 2",
            "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id) \
             SELECT $2, $1, $3 WHERE $4 IS NOT NULL",
            "INSERT INTO customers.departure_deals (workspace_id, departure_id, deal_id, status, was_seen, \
             held_by_proposal, held_by_documentation, held_until, follows_the_broker) \
             SELECT $2, $1, $4, 'held', true, true, false, current_date + 30, true WHERE $3 IS NOT NULL",
        ] {
            sqlx::query(sql)
                .bind(departure_id)
                .bind(workspace_id)
                .bind(people[2].id())
                .bind(deal.id())
                .execute(&pool)
                .await
                .unwrap();
        }
        let free = async || -> Vec<Uuid> {
            sqlx::query_scalar(
                "SELECT id FROM customers.contacts WHERE workspace_id = $1 ORDER BY id FOR SHARE SKIP LOCKED",
            )
            .bind(workspace_id)
            .fetch_all(&pool)
            .await
            .unwrap()
        };
        let [owner, party, held, other] = [0, 1, 2, 3].map(|index| people[index].id());

        let mut before = pool.begin().await.unwrap();
        sqlx::query("SELECT FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(owner)
            .execute(&mut *before)
            .await
            .unwrap();
        let mut closing = pool.begin().await.unwrap();
        let hold = async {
            let with = Held {
                parties: true,
                owner_ids: &[owner],
            };
            hold_customers(&mut closing, (workspace_id, deal.id()), with)
                .await
                .unwrap();
        };
        let look = async {
            let waiting = "SELECT EXISTS (SELECT FROM pg_stat_activity \
                WHERE datname = current_database() AND wait_event_type = 'Lock')";
            let is_waiting = async {
                while !sqlx::query_scalar::<_, bool>(waiting)
                    .fetch_one(&pool)
                    .await
                    .unwrap()
                {
                    tokio::task::yield_now().await;
                }
            };
            tokio::time::timeout(std::time::Duration::from_secs(10), is_waiting)
                .await
                .expect("the closing did not wait for the customer");
            let free = free().await;
            before.commit().await.unwrap();
            free
        };
        let ((), while_waiting) = tokio::join!(hold, look);

        assert_eq!(while_waiting, [party, held, other]);
        assert_eq!(free().await, [other]);
    }
}
