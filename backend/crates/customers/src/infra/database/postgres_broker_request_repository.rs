use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use shared_kernel::{Actor, Channel, Encryption, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::departure_package::request::{
    Taken, ask_to_confirm_again, confirm_items, hold, is_kept_by_a_deal,
    is_kept_by_a_rental_that_stays, take_copy, waits_for_a_property,
};
use super::departure_requests::name_for_the_broker;
use super::erasure::{deals_of, end_erasure_passed_on};
use super::owned_properties::OwnedProperties;
use super::owner_notices::tell_member;
use super::{data_facts, erasure_closings, membership, stored};
use crate::application::audit::{
    customer_request_answered, customer_request_recorded, erasure_request_event,
};
use crate::application::ports::AccountPeople;
use crate::application::repositories::traits::{
    BrokerRequest, BrokerRequestAnswer, BrokerRequestRepository, CustomerPlace,
    CustomerRequestKind, Departed, DueRequest, ErasureChange, KnownCustomer, NewBrokerRequest,
    OwnDeparture, SearchedNumber, ShownToErase, WaitingErasure,
};
use crate::enterprise::entities::{
    DataBlock, ErasureTarget, OwnerNoticeKind, reminds_questions_told_until,
};

/// Read by owner and admin on the request that their yes opens.
const REASON: &str = "Pedido registrado por quem trouxe o cliente, depois de sair.";

/// The customers this person ($2) still counts as theirs in the account they left ($1). Whoever was
/// erased, merged or given to somebody else is not found.
const THEIRS: &str = "customers.contacts c \
     JOIN customers.departures e ON e.workspace_id = c.workspace_id AND e.member_id = c.owner_member_id \
     LEFT JOIN customers.departure_contacts l ON l.departure_id = e.id AND l.contact_id = c.id \
     WHERE e.id = $1 AND e.user_id = $2 AND c.anonymized_at IS NULL AND c.merged_into_id IS NULL \
     AND (l.contact_id IS NOT NULL OR c.deleted_at IS NOT NULL)";

const PLACE: &str = "CASE WHEN l.contact_id IS NULL THEN 'removed' \
     WHEN l.left_at IS NULL THEN 'held' ELSE 'left' END";

pub struct PostgresBrokerRequestRepository {
    pool: PgPool,
    encryption: Encryption,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresBrokerRequestRepository {
    pub fn new(pool: PgPool, encryption: Encryption, properties: Arc<dyn OwnedProperties>) -> Self {
        Self {
            pool,
            encryption,
            properties,
        }
    }
}

fn refused(message: &str) -> UseCaseError {
    UseCaseError::Refused(message.into())
}

fn context(request_id: Uuid) -> String {
    format!("customers.broker_request:{request_id}")
}

fn is_the_number(block: DataBlock, known: &Value, searched: &SearchedNumber) -> bool {
    match block {
        DataBlock::Document => known["number"]
            .as_str()
            .is_some_and(|number| searched.documents.iter().any(|one| one == number)),
        _ => known.as_str().is_some() && known.as_str() == searched.whatsapp.as_deref(),
    }
}

/// The caller holds the customer.
async fn find_theirs(
    conn: &mut PgConnection,
    from: OwnDeparture,
    contact_id: Uuid,
) -> Result<Option<(CustomerPlace, String, Uuid)>, UseCaseError> {
    let row: Option<(String, String, Uuid)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PLACE}, c.name, e.member_id FROM {THEIRS} AND c.id = $3"
    )))
    .bind(from.departure_id)
    .bind(from.user_id)
    .bind(contact_id)
    .fetch_optional(conn)
    .await?;
    row.map(|(place, name, member_id)| {
        let place = stored("customer place", CustomerPlace::parse(&place))?;
        Ok((place, name, member_id))
    })
    .transpose()
}

/// The term erased the copy of the agency, and the request goes on because of a property or an authorization.
async fn is_erased_by_the_term(
    conn: &mut PgConnection,
    departed: Departed,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_contacts WHERE workspace_id = $1 AND departure_id = $2 \
         AND contact_id = $3 AND original_erased_at IS NOT NULL)",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_one(conn)
    .await?)
}

/// The agency already loses its copy, and can no longer give that up. A request about a held customer
/// may still be cancelled, so it does not count.
async fn is_on_the_way(conn: &mut PgConnection, departed: Departed) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_requests WHERE departure_id = $1 AND contact_id = $2 \
         AND kind = 'erasure' AND erasure_request_id IS NULL) \
         OR EXISTS (SELECT FROM customers.erasure_requests WHERE workspace_id = $3 AND contact_id = $2 \
         AND target = 'contact' AND status = 'open' AND departed_at IS NOT NULL) \
         OR EXISTS (SELECT FROM customers.broker_requests WHERE departure_id = $1 AND contact_id = $2 \
         AND waits_for_copy)",
    )
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .bind(departed.workspace_id)
    .fetch_one(conn)
    .await?)
}

/// The page already asks this person about the whole customer.
async fn is_asked_already(
    conn: &mut PgConnection,
    departed: Departed,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_requests WHERE departure_id = $1 AND contact_id = $2 \
         AND kind = 'erasure' AND block IS NULL AND document_id IS NULL AND answer IS NULL \
         AND customer_name IS NOT NULL AND NOT waits_for_hold)",
    )
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_one(conn)
    .await?)
}

async fn tell_managers(
    conn: &mut PgConnection,
    departed: Departed,
    (broker, actor): (Uuid, Option<Uuid>),
    people: &AccountPeople,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let Departed {
        workspace_id,
        contact_id,
        ..
    } = departed;
    let about = (OwnerNoticeKind::CustomerRequest, actor);
    for member_id in people.who_answers(broker, broker) {
        tell_member(conn, workspace_id, contact_id, member_id, about, now).await?;
    }
    Ok(())
}

async fn open_whole_request(
    conn: &mut PgConnection,
    departed: Departed,
) -> Result<Option<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM customers.erasure_requests WHERE workspace_id = $1 AND contact_id = $2 \
         AND target = 'contact' AND status = 'open' FOR UPDATE",
    )
    .bind(departed.workspace_id)
    .bind(departed.contact_id)
    .fetch_optional(conn)
    .await?)
}

/// Who said yes to it.
struct Confirmed<'a> {
    actor: &'a Actor,
    author: Uuid,
    broker: Uuid,
    people: &'a AccountPeople,
}

/// Still in the agency: the whole customer is erased there by the routine, with the years a closed deal
/// keeps them and its question, and without a term to contest. Who left asked for it, so a contest of
/// theirs no longer counts, but their page stays as it was: they read only that the request was sent.
async fn erase_held(
    conn: &mut PgConnection,
    departed: Departed,
    open: Option<Uuid>,
    by: Confirmed<'_>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let Departed {
        workspace_id,
        contact_id,
        ..
    } = departed;
    if let Some(id) = open {
        sqlx::query(
            "UPDATE customers.erasure_requests SET contested_at = NULL, contested_by_member_id = NULL, \
             contest_reason = NULL, attach_until = NULL, agreed_at = $2 WHERE id = $1",
        )
        .bind(id)
        .bind(now)
        .execute(conn)
        .await?;
        return Ok(());
    }
    let request_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, \
         requested_by_member_id, requested_by_user_id, reason, created_at, contest_until, agreed_at) \
         VALUES ($1, $2, $3, 'contact', $4, $5, $6, $7, $8, $9, $8)",
    )
    .bind(request_id)
    .bind(workspace_id)
    .bind(contact_id)
    .bind(by.broker)
    .bind(by.author)
    .bind(by.actor.user_id())
    .bind(REASON)
    .bind(now)
    .bind(clock::business_date(now))
    .execute(&mut *conn)
    .await?;
    erasure_closings::carry(conn, workspace_id, (request_id, contact_id), by.people, now).await?;
    let change = ErasureChange {
        request_id,
        contact_id,
        target: ErasureTarget::Contact,
    };
    outbox::publish(conn, &erasure_request_event(by.actor, "open", change)?).await
}

#[derive(sqlx::FromRow)]
struct RequestRow {
    id: Uuid,
    departure_id: Uuid,
    user_id: Uuid,
    left_at: OffsetDateTime,
    contact_id: Uuid,
    place: String,
    is_copy_erased: bool,
    kind: String,
    customer_name: Vec<u8>,
    note: Option<String>,
    created_at: OffsetDateTime,
}

type WaitingRow = (Uuid, Option<String>, Uuid, Uuid, OffsetDateTime);

fn waiting_from(row: WaitingRow) -> WaitingErasure {
    let (contact_id, customer_name, departure_id, user_id, left_at) = row;
    WaitingErasure {
        contact_id,
        customer_name,
        departure_id,
        user_id,
        left_at,
    }
}

fn listed(rows: Vec<(Uuid, Uuid, Uuid, Uuid)>) -> Vec<DueRequest> {
    let rows = rows.into_iter();
    rows.map(
        |(request_id, workspace_id, departure_id, contact_id)| DueRequest {
            request_id,
            departed: Departed {
                workspace_id,
                departure_id,
                contact_id,
            },
        },
    )
    .collect()
}

fn kind_from(kind: &str) -> Result<CustomerRequestKind, UseCaseError> {
    stored("broker_requests.kind", CustomerRequestKind::parse(kind))
}

#[async_trait]
impl BrokerRequestRepository for PostgresBrokerRequestRepository {
    async fn workspace_of(&self, from: OwnDeparture) -> Result<Option<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT workspace_id FROM customers.departures WHERE id = $1 AND user_id = $2",
        )
        .bind(from.departure_id)
        .bind(from.user_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn search(
        &self,
        from: OwnDeparture,
        number: &SearchedNumber,
    ) -> Result<Vec<KnownCustomer>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        // Only what this person filled in. Replaced by the agency, it is the value kept for them, or the
        // one of the departure when the change came later.
        let rows: Vec<(Uuid, Uuid, String, String, Option<Vec<u8>>)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT c.workspace_id, c.id, c.name, f.block, \
                 CASE WHEN f.replaced_at IS NOT NULL THEN coalesce(f.kept_value, d.value) END \
                 FROM customers.contact_data_facts f JOIN LATERAL (SELECT c.*, e.member_id, e.id AS departure_id, \
                 e.left_at AS departed_at FROM {THEIRS} AND c.id = f.contact_id) c ON c.member_id = f.member_id \
                 LEFT JOIN customers.departure_fields d ON d.departure_id = c.departure_id AND d.contact_id = c.id \
                 AND d.block = f.block AND f.replaced_at >= c.departed_at \
                 WHERE f.workspace_id = (SELECT workspace_id FROM customers.departures WHERE id = $1) \
                 AND f.block IN ('document', 'whatsapp') AND CASE WHEN f.replaced_at IS NOT NULL \
                 THEN num_nonnulls(f.kept_value, d.value) > 0 \
                 WHEN f.block = 'document' THEN c.document = ANY ($3) ELSE c.whatsapp = $4 END \
                 ORDER BY c.id, f.block"
            )))
            .bind(from.departure_id)
            .bind(from.user_id)
            .bind(&number.documents)
            .bind(&number.whatsapp)
            .fetch_all(&mut *conn)
            .await?;
        let mut found: Vec<KnownCustomer> = Vec::new();
        let mut by_whatsapp: Vec<String> = Vec::new();
        for (workspace_id, contact_id, name, block, replaced) in rows {
            if found
                .last()
                .is_some_and(|last| last.contact_id == contact_id)
            {
                continue;
            }
            let is_whatsapp = block == DataBlock::Whatsapp.as_str();
            if let Some(value) = replaced {
                let block = stored("contact_data_facts.block", DataBlock::parse(&block))?;
                let known = data_facts::decrypted(&self.encryption, contact_id, block, &value)?;
                if !is_the_number(block, &known, number) {
                    continue;
                }
            }
            let departed = Departed {
                workspace_id,
                departure_id: from.departure_id,
                contact_id,
            };
            let name = name_for_the_broker(&mut conn, &self.encryption, departed, &name).await?;
            if is_whatsapp {
                if by_whatsapp.contains(&name) {
                    return Err(UseCaseError::validation(
                        "number",
                        "Mais de um cliente seu tem este WhatsApp e este nome. Digite o CPF ou CNPJ inteiro.",
                    ));
                }
                by_whatsapp.push(name.clone());
            }
            found.push(KnownCustomer { contact_id, name });
        }
        Ok(found)
    }

    async fn record(
        &self,
        new: NewBrokerRequest,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let not_found = || UseCaseError::NotFound("contact");
        let workspace_id = self.workspace_of(new.from).await?.ok_or_else(not_found)?;
        let departed = Departed {
            workspace_id,
            departure_id: new.from.departure_id,
            contact_id: new.contact_id,
        };
        let mut tx = self.pool.begin().await?;
        hold(&mut tx, departed).await?;
        let theirs = find_theirs(&mut tx, new.from, new.contact_id).await?;
        let (_, current, broker) = theirs.ok_or_else(not_found)?;
        if new.kind == CustomerRequestKind::Erasure {
            if is_asked_already(&mut tx, departed).await? {
                return Err(refused(
                    "Já existe um pedido para apagar este cliente nesta página. Responda a ele.",
                ));
            }
            if is_on_the_way(&mut tx, departed).await? {
                return Ok(());
            }
        }
        let name = name_for_the_broker(&mut tx, &self.encryption, departed, &current).await?;
        let id = Uuid::now_v7();
        let recorded = sqlx::query(
            "INSERT INTO customers.broker_requests (id, workspace_id, departure_id, contact_id, kind, \
             customer_name, note, created_at, told_on) SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9 \
             WHERE NOT EXISTS (SELECT FROM customers.broker_requests same WHERE same.departure_id = $3 \
             AND same.contact_id = $4 AND same.kind = $5 AND same.answer IS NULL AND same.note IS NOT DISTINCT FROM $7)",
        )
        .bind(id)
        .bind(workspace_id)
        .bind(departed.departure_id)
        .bind(departed.contact_id)
        .bind(new.kind.as_str())
        .bind(self.encryption.encrypt(&context(id), &name)?)
        .bind(new.note)
        .bind(now)
        .bind(clock::business_date(now))
        .execute(&mut *tx)
        .await?;
        if recorded.rows_affected() == 0 {
            return Ok(());
        }
        tell_managers(&mut tx, departed, (broker, Some(broker)), people, now).await?;
        let person = Actor::new(new.from.user_id, workspace_id, Vec::new(), Channel::Web);
        let audit = customer_request_recorded(&person, departed.contact_id, id, new.kind)?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list(&self, workspace_id: Uuid) -> Result<Vec<BrokerRequest>, UseCaseError> {
        // shortcut: the first 500 open ones; page them if there are ever more.
        let rows: Vec<RequestRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT r.id, r.departure_id, e.user_id, e.left_at, r.contact_id, {PLACE} AS place, \
             l.original_erased_at IS NOT NULL AS is_copy_erased, r.kind, r.customer_name, r.note, r.created_at FROM customers.broker_requests r \
             JOIN customers.departures e ON e.id = r.departure_id \
             LEFT JOIN customers.departure_contacts l ON l.departure_id = r.departure_id AND l.contact_id = r.contact_id \
             WHERE r.workspace_id = $1 AND r.answer IS NULL AND r.customer_name IS NOT NULL \
             ORDER BY r.created_at, r.id LIMIT 500"
        )))
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        let mut conn = self.pool.acquire().await?;
        let mut requests = Vec::with_capacity(rows.len());
        for row in rows {
            let kind = kind_from(&row.kind)?;
            let place = stored("customer place", CustomerPlace::parse(&row.place))?;
            let properties = self.properties.as_ref();
            // As `answer` decides: the held and the removed ones go by another way.
            requests.push(BrokerRequest {
                waits_for_property_copy: kind == CustomerRequestKind::Erasure
                    && place == CustomerPlace::Left
                    && waits_for_a_property(&mut conn, properties, workspace_id, row.contact_id)
                        .await?,
                place,
                kind,
                customer_name: self
                    .encryption
                    .decrypt(&context(row.id), &row.customer_name)?,
                id: row.id,
                departure_id: row.departure_id,
                user_id: row.user_id,
                left_at: row.left_at,
                contact_id: row.contact_id,
                is_copy_erased: row.is_copy_erased,
                note: row.note,
                recorded_at: row.created_at,
            });
        }
        Ok(requests)
    }

    async fn list_to_confirm(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<WaitingErasure>, UseCaseError> {
        // shortcut: the first 500; page them if there are ever more.
        let rows: Vec<WaitingRow> = sqlx::query_as(
            "SELECT l.contact_id, c.name, l.departure_id, e.user_id, e.left_at \
             FROM customers.departure_contacts l JOIN customers.departures e ON e.id = l.departure_id \
             LEFT JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
             AND c.anonymized_at IS NULL \
             WHERE l.workspace_id = $1 AND l.items_told_on IS NOT NULL \
             ORDER BY e.left_at, l.departure_id, l.contact_id LIMIT 500",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(waiting_from).collect())
    }

    async fn list_waiting_for_property_copy(
        &self,
        workspace_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<WaitingErasure>, UseCaseError> {
        // The ones that `due` erases from the agency. The other requests say it in their own lists.
        // Nothing here may change when who left answers, or the list would tell it: only the routine changes it.
        // shortcut: the first 500; page them if there are ever more.
        let rows: Vec<WaitingRow> = sqlx::query_as(
            "SELECT DISTINCT r.contact_id, c.name, r.departure_id, e.user_id, e.left_at \
             FROM customers.departure_requests r JOIN customers.departures e ON e.id = r.departure_id \
             LEFT JOIN customers.contacts c ON c.workspace_id = r.workspace_id AND c.id = r.contact_id \
             AND c.anonymized_at IS NULL \
             WHERE r.workspace_id = $1 AND r.kind = 'erasure' AND r.copy_erased_at IS NULL \
             AND r.erasure_request_id IS NULL AND NOT EXISTS (SELECT FROM customers.departure_contacts l \
             WHERE l.departure_id = r.departure_id AND l.contact_id = r.contact_id AND l.items_told_on IS NOT NULL) \
             ORDER BY e.left_at, r.departure_id, r.contact_id LIMIT 500",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        let mut conn = self.pool.acquire().await?;
        let properties = self.properties.as_ref();
        let mut for_a_copy = Vec::new();
        for one in rows.into_iter().map(waiting_from) {
            let contact_id = one.contact_id;
            let copies = properties.list_only_copies(&mut conn, workspace_id, contact_id);
            if copies.await?.is_empty() {
                continue;
            }
            // Once who left erases them too, the copy may never be made, and this one stays for years.
            let deal_ids = deals_of(&mut conn, workspace_id, contact_id).await?;
            let departed = Departed {
                workspace_id,
                departure_id: one.departure_id,
                contact_id,
            };
            let is_kept = is_kept_by_a_deal(&mut conn, workspace_id, contact_id, &deal_ids, now)
                .await?
                || is_kept_by_a_rental_that_stays(&mut conn, properties, departed, now).await?;
            if !is_kept {
                for_a_copy.push(one);
            }
        }
        Ok(for_a_copy)
    }

    async fn kind_of(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CustomerRequestKind>, UseCaseError> {
        let kind: Option<String> = sqlx::query_scalar(
            "SELECT kind FROM customers.broker_requests WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        kind.map(|kind| kind_from(&kind)).transpose()
    }

    async fn answer(
        &self,
        actor: &Actor,
        id: Uuid,
        answer: BrokerRequestAnswer,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let workspace_id = actor.workspace_id();
        let author = actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        let mut tx = membership::begin(&self.pool, actor.into(), &[]).await?;
        let (departure_id, contact_id, user_id): (Uuid, Uuid, Uuid) = sqlx::query_as(
            "SELECT r.departure_id, r.contact_id, e.user_id FROM customers.broker_requests r \
             JOIN customers.departures e ON e.id = r.departure_id WHERE r.workspace_id = $1 AND r.id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("customer request"))?;
        let departed = Departed {
            workspace_id,
            departure_id,
            contact_id,
        };
        hold(&mut tx, departed).await?;
        let (kind, is_answered): (String, bool) = sqlx::query_as(
            "SELECT kind, answer IS NOT NULL FROM customers.broker_requests WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if is_answered {
            return Err(refused("Este pedido já foi respondido."));
        }
        let from = OwnDeparture {
            departure_id,
            user_id,
        };
        let is_erasure = kind_from(&kind)? == CustomerRequestKind::Erasure;
        let mut storage_keys = Vec::new();
        let mut waits_for_copy = false;
        let (step, reason, saw_held, shown) = match answer {
            BrokerRequestAnswer::Refused { reason } => {
                ("refused", Some(reason), None, ShownToErase::default())
            }
            BrokerRequestAnswer::Done { saw_held, shown } => ("done", None, saw_held, shown),
        };
        // Given to somebody else meanwhile, the customer is not of who asked any more.
        if step == "done" && is_erasure {
            let held_or_removed_by = if is_erased_by_the_term(&mut tx, departed).await? {
                None
            } else {
                let theirs = find_theirs(&mut tx, from, contact_id).await?;
                let (place, _, broker) = theirs.ok_or_else(|| {
                    refused("Este cliente não é mais de quem saiu. Recuse o pedido e apague na ficha, se for o caso.")
                })?;
                (place != CustomerPlace::Left).then_some((place, broker))
            };
            let is_held = matches!(held_or_removed_by, Some((CustomerPlace::Held, _)));
            // The hold ended, and the page said that everything would be erased.
            if saw_held != Some(is_held) {
                return Err(UseCaseError::Conflict("customer request".into()));
            }
            let open = match held_or_removed_by {
                Some(_) => open_whole_request(&mut tx, departed).await?,
                None => None,
            };
            if open.is_none() && matches!(held_or_removed_by, Some((CustomerPlace::Removed, _))) {
                return Err(refused(
                    "Quem saiu já tinha removido este cliente. Apague em Clientes removidos, e este pedido se encerra.",
                ));
            }
            confirm_items(&mut tx, self.properties.as_ref(), departed, &shown, now).await?;
            if let Some((_, broker)) = held_or_removed_by {
                let by = Confirmed {
                    actor,
                    author,
                    broker,
                    people,
                };
                erase_held(&mut tx, departed, open, by, now).await?;
            } else if !is_on_the_way(&mut tx, departed).await? {
                let properties = self.properties.as_ref();
                // As the list says: erased at once, it would tell what who left answered about another person.
                let waits =
                    waits_for_a_property(&mut tx, properties, workspace_id, contact_id).await?;
                let taken = if waits {
                    Taken::Kept
                } else {
                    take_copy(&mut tx, properties, departed, actor.user_id(), now).await?
                };
                match taken {
                    Taken::Erased(keys) => storage_keys = keys,
                    Taken::Kept | Taken::NotConfirmed => waits_for_copy = true,
                }
            }
        }
        sqlx::query(
            "UPDATE customers.broker_requests SET answer = $2, answered_at = $3, answered_by_member_id = $4, \
             answered_by_user_id = $5, refuse_reason = $6, waits_for_copy = $7, customer_name = NULL, note = NULL \
             WHERE id = $1",
        )
        .bind(id)
        .bind(step)
        .bind(now)
        .bind(author)
        .bind(actor.user_id())
        .bind(reason)
        .bind(waits_for_copy)
        .execute(&mut *tx)
        .await?;
        outbox::publish(
            &mut tx,
            &customer_request_answered(actor, contact_id, id, step)?,
        )
        .await?;
        tx.commit().await?;
        Ok(storage_keys)
    }

    async fn to_remind(&self, now: OffsetDateTime) -> Result<Vec<(Uuid, Uuid)>, UseCaseError> {
        Ok(sqlx::query_as(
            "SELECT id, workspace_id FROM customers.broker_requests \
             WHERE answer IS NULL AND told_on <= $1 ORDER BY created_at, id",
        )
        .bind(reminds_questions_told_until(now))
        .fetch_all(&self.pool)
        .await?)
    }

    async fn remind(
        &self,
        id: Uuid,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let row: Option<(Uuid, Uuid, Uuid, Uuid)> = sqlx::query_as(
            "UPDATE customers.broker_requests r SET told_on = $2 FROM customers.departures e \
             WHERE r.id = $1 AND e.id = r.departure_id AND r.answer IS NULL AND r.told_on <= $3 \
             RETURNING r.workspace_id, r.departure_id, r.contact_id, e.member_id",
        )
        .bind(id)
        .bind(clock::business_date(now))
        .bind(reminds_questions_told_until(now))
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((workspace_id, departure_id, contact_id, broker)) = row {
            let departed = Departed {
                workspace_id,
                departure_id,
                contact_id,
            };
            tell_managers(&mut tx, departed, (broker, None), people, now).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn due(&self) -> Result<Vec<DueRequest>, UseCaseError> {
        let rows = sqlx::query_as(
            "SELECT id, workspace_id, departure_id, contact_id FROM customers.broker_requests \
             WHERE waits_for_copy ORDER BY id",
        );
        Ok(listed(rows.fetch_all(&self.pool).await?))
    }

    async fn open_after_the_term(&self) -> Result<Vec<DueRequest>, UseCaseError> {
        let rows = sqlx::query_as(
            "SELECT r.id, r.workspace_id, r.departure_id, r.contact_id FROM customers.broker_requests r \
             JOIN customers.departure_contacts l ON l.departure_id = r.departure_id AND l.contact_id = r.contact_id \
             WHERE r.kind = 'erasure' AND r.answer IS NULL AND l.original_erased_at IS NOT NULL ORDER BY r.id",
        );
        Ok(listed(rows.fetch_all(&self.pool).await?))
    }

    async fn end_if_not_named(
        &self,
        due: DueRequest,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let Departed {
            workspace_id,
            contact_id,
            ..
        } = due.departed;
        let mut tx = self.pool.begin().await?;
        hold(&mut tx, due.departed).await?;
        let is_named = self
            .properties
            .is_named(&mut tx, workspace_id, contact_id)
            .await?;
        if !is_named {
            end_erasure_passed_on(&mut tx, workspace_id, contact_id, "expired", now).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn forget_refusals(&self, answered_until: OffsetDateTime) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE customers.broker_requests r SET refuse_reason = NULL FROM customers.departure_contacts l \
             WHERE r.refuse_reason IS NOT NULL AND r.answered_at <= $1 AND l.departure_id = r.departure_id \
             AND l.contact_id = r.contact_id AND l.original_erased_at IS NOT NULL",
        )
        .bind(answered_until)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn settle(
        &self,
        due: DueRequest,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        hold(&mut tx, due.departed).await?;
        let confirmed_by: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT answered_by_user_id, answered_by_member_id FROM customers.broker_requests WHERE id = $1 AND waits_for_copy FOR UPDATE",
        )
        .bind(due.request_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((confirmed_by, member_id)) = confirmed_by else {
            return Ok(Vec::new());
        };
        let taken = take_copy(
            &mut tx,
            self.properties.as_ref(),
            due.departed,
            confirmed_by,
            now,
        )
        .await?;
        let storage_keys = match taken {
            Taken::Erased(storage_keys) => {
                sqlx::query(
                    "UPDATE customers.broker_requests SET waits_for_copy = false WHERE id = $1",
                )
                .bind(due.request_id)
                .execute(&mut *tx)
                .await?;
                storage_keys
            }
            Taken::Kept => Vec::new(),
            Taken::NotConfirmed => {
                ask_to_confirm_again(&mut tx, due.departed, member_id, people, now).await?;
                Vec::new()
            }
        };
        tx.commit().await?;
        Ok(storage_keys)
    }
}
