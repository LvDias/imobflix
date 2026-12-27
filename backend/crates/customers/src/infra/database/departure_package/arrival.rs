use std::collections::{HashMap, HashSet};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use shared_kernel::{Document, DocumentType, Encryption, UseCaseError, outbox};
use sqlx::types::Json;
use sqlx::{Connection, PgConnection};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::{
    PackagedContact, PackagedDeal, PackagedFile, PackagedLabel, activities, contacts, finish_deals,
    hold_people, property_searches, referrals, stored,
};
use crate::application::audit::contact_arrived;
use crate::application::repositories::traits::{ArrivedFile, Arriving, Departed, PackedFile};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityData, ActivityTarget, Contact, ContactData, DataBlock,
    MAX_LABELS, PropertySearch,
};
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, FunnelKind, LeadSource, Placement, RecordKind, WhatsApp,
    original_term,
};
use crate::infra::database::departure_requests::waits_to_be_erased;
use crate::infra::database::postgres_departure_repository::people_of;
use crate::infra::database::{places, stages};

pub(super) fn opened<T: DeserializeOwned>(
    encryption: &Encryption,
    context: &str,
    content: &[u8],
) -> Result<T, UseCaseError> {
    serde_json::from_str(&encryption.decrypt(context, content)?)
        .map_err(|_| UseCaseError::Internal("a package could not be read".into()))
}

fn opened_file(
    encryption: &Encryption,
    id: Uuid,
    details: &[u8],
) -> Result<PackagedFile, UseCaseError> {
    let context = format!("customers.departure_package_file:{id}");
    opened(encryption, &context, details)
}

/// The name in what waits for the broker, or in the record that arrived. None: neither exists any more.
pub async fn name_outside(
    conn: &mut PgConnection,
    encryption: &Encryption,
    departed: Departed,
) -> Result<Option<String>, UseCaseError> {
    let found: Option<(Uuid, Option<Vec<u8>>, Option<String>)> = sqlx::query_as(
        "SELECT p.id, f.value, kept.name FROM customers.departure_packages p \
         LEFT JOIN customers.departure_package_fields f ON f.package_id = p.id AND f.block = 'name' \
         LEFT JOIN customers.arrivals a ON a.package_id = p.id \
         LEFT JOIN customers.contacts there ON there.id = a.contact_id \
         LEFT JOIN customers.contacts kept ON kept.id = coalesce(there.merged_into_id, there.id) \
         AND kept.anonymized_at IS NULL \
         WHERE p.workspace_id = $1 AND p.departure_id = $2 AND p.contact_id = $3",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_optional(conn)
    .await?;
    let Some((package_id, waiting, arrived)) = found else {
        return Ok(None);
    };
    let Some(waiting) = waiting else {
        return Ok(arrived);
    };
    let context = format!("customers.departure_package:{package_id}:name");
    opened(encryption, &context, &waiting).map(Some)
}

/// Of a file `f` and its package `k`. $2 is the instant of `loss_decided_until`.
pub const GIVEN_UP: &str = "EXISTS (SELECT FROM customers.departure_losses x WHERE x.departure_id = k.departure_id \
     AND x.contact_id = k.contact_id AND x.document_id = f.document_id AND x.ended_at IS NULL AND x.decided_at <= $2)";

#[derive(sqlx::FromRow)]
struct PackedRow {
    id: Uuid,
    details: Vec<u8>,
    storage_key: String,
    sha256: Vec<u8>,
    is_given_up: bool,
}

pub async fn files_of(
    conn: &mut PgConnection,
    encryption: &Encryption,
    package_id: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<PackedFile>, UseCaseError> {
    let rows: Vec<PackedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT f.id, f.details, f.storage_key, f.sha256, {GIVEN_UP} AS is_given_up \
         FROM customers.departure_package_files f JOIN customers.departure_packages k ON k.id = f.package_id \
         WHERE k.id = $1 AND f.storage_key IS NOT NULL ORDER BY f.id"
    )))
    .bind(package_id)
    .bind(original_term::loss_decided_until(now))
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(PackedFile {
                id: row.id,
                storage_key: row.storage_key,
                content_type: opened_file(encryption, row.id, &row.details)?.content_type,
                sha256: row.sha256,
                is_given_up: row.is_given_up,
            })
        })
        .collect()
}

/// The individual account where a customer arrives, and its owner.
#[derive(Clone, Copy)]
struct Destination {
    workspace_id: Uuid,
    broker: Uuid,
}

/// Writes one package in the individual account and erases it, all or nothing. No event of a new
/// lead or of a closed deal comes from here.
pub async fn insert(
    conn: &mut PgConnection,
    encryption: &Encryption,
    arriving: Arriving,
    workspace_id: Uuid,
    copies: &[ArrivedFile],
    now: OffsetDateTime,
) -> Result<Vec<String>, UseCaseError> {
    let Arriving {
        package_id,
        departed,
        user_id: broker,
    } = arriving;
    let to = Destination {
        workspace_id,
        broker,
    };
    hold_people(conn, departed).await?;
    let content: Option<Vec<u8>> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT content FROM customers.departure_packages k \
         WHERE k.id = $1 AND k.content IS NOT NULL AND NOT {} FOR UPDATE",
        waits_to_be_erased("k")
    )))
    .bind(package_id)
    .fetch_optional(&mut *conn)
    .await?;
    // It was erased or will be, or another run delivered it.
    let Some(content) = content else {
        return Ok(Vec::new());
    };
    referrals::hold(conn, departed.workspace_id, departed.contact_id).await?;
    let tainted = deals_with_someone_erased(conn, departed, workspace_id).await?;
    let context = format!("customers.departure_package:{package_id}");
    let package: PackagedContact = opened(encryption, &context, &content)?;

    let mut data = ContactData::named(String::new(), WhatsApp::restore(String::new()), now);
    let mut changes = Map::new();
    let mut fields = Vec::new();
    let blocks: Vec<(String, Option<Date>, Vec<u8>)> = sqlx::query_as(
        "SELECT block, changed_on, value FROM customers.departure_package_fields \
         WHERE package_id = $1 ORDER BY block",
    )
    .bind(package_id)
    .fetch_all(&mut *conn)
    .await?;
    for (name, changed_on, value) in blocks {
        let block = stored("departure_package_fields.block", DataBlock::parse(&name))?;
        let value: Value = opened(encryption, &format!("{context}:{name}"), &value)?;
        stored(
            "departure_package_fields.value",
            block.put_in(&mut data, &value),
        )?;
        if let Some(changed_on) = changed_on {
            changes.insert(name, json!(changed_on.to_string()));
        }
        fields.push(block.as_str());
    }
    // The document may be the one of the broker, from before the agency changed person to company.
    data.contact_type = match data.document.as_ref().map(Document::document_type) {
        Some(DocumentType::Cpf) => ContactType::Person,
        Some(DocumentType::Cnpj) => ContactType::Company,
        None => stored(
            "departure_packages.contact_type",
            ContactType::parse(&package.contact_type),
        )?,
    };
    data.profiles = package
        .profiles
        .iter()
        .map(|profile| {
            stored(
                "departure_packages.profiles",
                ContactProfile::parse(profile),
            )
        })
        .collect::<Result<_, _>>()?;
    data.first_contact_on = package.first_contact_on;
    data.source = package
        .source
        .map(|source| stored("departure_packages.source", LeadSource::parse(&source)))
        .transpose()?;
    let contact = Contact::restore(Uuid::now_v7(), workspace_id, 1, data);
    let contact_id = contact.id();
    let repeated_document_of = insert_contact(conn, encryption, &contact).await?;
    if repeated_document_of.is_some() {
        fields.retain(|field| *field != DataBlock::Document.as_str());
    }
    insert_labels(conn, to, ("contact", contact_id), &package.labels).await?;
    for entry in &package.history {
        activities::insert_packaged(conn, workspace_id, [Some(contact_id), None], broker, entry)
            .await?;
    }
    if let Some(search) = package.property_search {
        let search: PropertySearch = search.try_into()?;
        property_searches::insert(conn, (workspace_id, contact_id), &search, broker, now).await?;
    }

    let deals = arrive_deals(
        conn,
        encryption,
        arriving,
        to,
        contact_id,
        &package.deal_ids,
        now,
    )
    .await?;
    let mut follow_ups = package.follow_ups;
    follow_ups.retain(|one| one.of_deal_id.is_none_or(|id| !tainted.contains(&id)));
    for follow_up in follow_ups {
        sqlx::query(
            "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, deal_id, assignee_id, action, \
             due_on, due_time, completed_at, is_visit, note, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12)",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(contact_id)
        .bind(follow_up.deal_id.and_then(|id| deals.get(&id)))
        .bind(broker)
        .bind(follow_up.action)
        .bind(follow_up.due_on)
        .bind(follow_up.due_time)
        .bind(follow_up.completed_at)
        .bind(follow_up.is_visit)
        .bind(follow_up.note)
        .bind(now)
        .execute(&mut *conn)
        .await?;
    }
    for lead in package.leads {
        let Some(deal_id) = deals.get(&lead.deal_id) else {
            continue;
        };
        sqlx::query(
            "INSERT INTO customers.leads (id, workspace_id, contact_id, deal_id, intent, property_of_interest, \
             down_payment_cents, desired_installment_cents, received_at, version, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 1, $10, $10)",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(contact_id)
        .bind(deal_id)
        .bind(lead.intent)
        .bind(lead.property_of_interest)
        .bind(lead.down_payment_cents)
        .bind(lead.desired_installment_cents)
        .bind(lead.received_at)
        .bind(now)
        .execute(&mut *conn)
        .await?;
    }
    for closed in package.closed_deals {
        let day = closed.closed_on;
        let title = closed.property_title.map(|title| format!(": {title}"));
        let text = format!(
            "Negócio fechado na imobiliária em {:02}/{:02}/{}{}",
            day.day(),
            u8::from(day.month()),
            day.year(),
            title.unwrap_or_default()
        );
        note(conn, workspace_id, contact_id, text, now).await?;
    }

    let owner = (workspace_id, contact_id);
    let files = arrive_files(
        conn,
        encryption,
        arriving,
        owner,
        (&deals, &tainted),
        copies,
        now,
    )
    .await?;
    let erased_on: Option<Date> = sqlx::query_scalar(
        "SELECT documents_erased_on FROM customers.departure_packages WHERE id = $1",
    )
    .bind(package_id)
    .fetch_one(&mut *conn)
    .await?;
    if let Some(erased_on) = erased_on {
        let day = erased_on - Duration::days(1);
        let text = format!(
            "Os documentos foram apagados porque a conta não foi criada até {:02}/{:02}/{}",
            day.day(),
            u8::from(day.month()),
            day.year()
        );
        note(conn, workspace_id, contact_id, text, now).await?;
    }
    sqlx::query(
        "INSERT INTO customers.arrivals (workspace_id, contact_id, package_id, arrived_at, \
         repeated_document_of, changes, missing_files, files_may_name_others, documents_erased_on) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(package_id)
    .bind(now)
    .bind(repeated_document_of)
    .bind(Json(changes))
    .bind(&files.missing)
    .bind(files.may_name_others)
    .bind(erased_on)
    .execute(&mut *conn)
    .await?;
    let mut deal_ids: Vec<Uuid> = deals.into_values().collect();
    deal_ids.sort_unstable();
    let audit = contact_arrived(
        workspace_id,
        contact_id,
        &fields,
        &files.document_ids,
        &deal_ids,
    )?;
    outbox::publish(conn, &audit).await?;
    let there = (workspace_id, broker);
    referrals::arrive(conn, encryption, departed, there, contact_id).await?;
    let keys = empty(conn, arriving, &files.unnamed, now).await?;
    referrals::end(conn, departed).await?;
    Ok(keys)
}

/// The deals of this customer with someone erased, in the same account after arriving or still on the way: what
/// may be about them does not come with another customer. The agency learns nothing of it.
async fn deals_with_someone_erased(
    conn: &mut PgConnection,
    departed: Departed,
    workspace_id: Uuid,
) -> Result<HashSet<Uuid>, UseCaseError> {
    let people = people_of("mine.deal_id");
    let there = format!(
        "FROM (SELECT deal_id FROM customers.deal_parties WHERE workspace_id = $1 AND contact_id = $2 \
         UNION SELECT deal_id FROM customers.activities WHERE workspace_id = $1 AND contact_id = $2 \
         AND kind = 'party_removed' AND deleted_at IS NULL) mine \
         CROSS JOIN LATERAL ({people}) person \
         JOIN customers.contacts origin ON origin.workspace_id = $1 AND origin.id = person.contact_id \
         JOIN customers.departure_packages k ON k.departure_id = $3 \
         AND k.contact_id = coalesce(origin.merged_into_id, origin.id) \
         LEFT JOIN customers.arrivals a ON a.workspace_id = $4 AND a.package_id = k.id \
         LEFT JOIN customers.contacts own ON own.workspace_id = $4 AND own.id = a.contact_id \
         LEFT JOIN customers.contacts c ON c.workspace_id = $4 AND c.id = coalesce(own.merged_into_id, own.id)"
    );
    // Another query after the lock: the one that waits still reads them as they were before. Together with who is
    // in a referral with this customer, by id, as a merge there takes them.
    let of_referrals = referrals::OTHER_THERE;
    let locked = format!(
        "SELECT FROM customers.contacts WHERE workspace_id = $4 \
         AND id IN (SELECT c.id {there} UNION SELECT c.id {of_referrals}) ORDER BY id FOR SHARE"
    );
    // After a restore, an arrival with no record is of who was erased or removed there.
    let erased = format!(
        "SELECT DISTINCT mine.deal_id {there} \
         WHERE c.anonymized_at IS NOT NULL OR k.erased_at IS NOT NULL \
         OR (k.arrived_at IS NOT NULL AND a.package_id IS NULL)"
    );
    sqlx::query(sqlx::AssertSqlSafe(locked))
        .bind(departed.workspace_id)
        .bind(departed.contact_id)
        .bind(departed.departure_id)
        .bind(workspace_id)
        .execute(&mut *conn)
        .await?;
    let deal_ids: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(erased))
        .bind(departed.workspace_id)
        .bind(departed.contact_id)
        .bind(departed.departure_id)
        .bind(workspace_id)
        .fetch_all(conn)
        .await?;
    Ok(deal_ids.into_iter().collect())
}

/// The CPF or CNPJ that the account already has does not repeat: the customer arrives without it,
/// and the answer says who has it. Who registers it at this same instant counts too.
async fn insert_contact(
    conn: &mut PgConnection,
    encryption: &Encryption,
    contact: &Contact,
) -> Result<Option<Uuid>, UseCaseError> {
    loop {
        let mut attempt = conn.begin().await?;
        match contacts::insert(&mut attempt, encryption, contact, None).await {
            Ok(()) => {
                attempt.commit().await?;
                return Ok(None);
            }
            Err(UseCaseError::Validation { .. }) => attempt.rollback().await?,
            Err(error) => return Err(error),
        }
        let data = contact.data();
        let same: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM customers.contacts WHERE workspace_id = $1 AND document = $2 \
             AND deleted_at IS NULL AND transferred_at IS NULL FOR KEY SHARE",
        )
        .bind(contact.workspace_id())
        .bind(data.document.as_ref().map(Document::number))
        .fetch_optional(&mut *conn)
        .await?;
        // Removed since then: the document is free again.
        let Some(same) = same else { continue };
        let without = ContactData {
            document: None,
            ..data.clone()
        };
        let without = Contact::restore(contact.id(), contact.workspace_id(), 1, without);
        contacts::insert(conn, encryption, &without, None).await?;
        return Ok(Some(same));
    }
}

/// By name, and created while the account has room for them.
async fn insert_labels(
    conn: &mut PgConnection,
    to: Destination,
    (target, target_id): (&str, Uuid),
    labels: &[PackagedLabel],
) -> Result<(), UseCaseError> {
    if labels.is_empty() {
        return Ok(());
    }
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('customers.labels:' || $1, 0))")
        .bind(to.workspace_id.to_string())
        .execute(&mut *conn)
        .await?;
    let link = format!(
        "INSERT INTO customers.{target}_labels (workspace_id, {target}_id, label_id) \
         SELECT $1, $2, id FROM customers.labels \
         WHERE workspace_id = $1 AND name_key = customers.search_key($3) AND deleted_at IS NULL"
    );
    for label in labels {
        sqlx::query(
            "INSERT INTO customers.labels (id, workspace_id, name, color, created_at, updated_at) \
             SELECT $1, $2, $3, $4, now(), now() WHERE (SELECT count(*) FROM customers.labels \
             WHERE workspace_id = $2 AND deleted_at IS NULL) < $5 \
             ON CONFLICT (workspace_id, name_key) WHERE deleted_at IS NULL DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(to.workspace_id)
        .bind(&label.name)
        .bind(&label.color)
        .bind(MAX_LABELS as i64)
        .execute(&mut *conn)
        .await?;
        sqlx::query(sqlx::AssertSqlSafe(link.clone()))
            .bind(to.workspace_id)
            .bind(target_id)
            .bind(&label.name)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// The new id of each deal. The first customer brings it, and the others join it.
async fn arrive_deals(
    conn: &mut PgConnection,
    encryption: &Encryption,
    arriving: Arriving,
    to: Destination,
    contact_id: Uuid,
    deal_ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<HashMap<Uuid, Uuid>, UseCaseError> {
    let departure_id = arriving.departed.departure_id;
    let rows: Vec<(Uuid, Vec<u8>, Option<Uuid>)> = sqlx::query_as(
        "SELECT deal_id, content, arrived_as FROM customers.departure_package_deals \
         WHERE departure_id = $1 AND deal_id = ANY ($2) AND content IS NOT NULL ORDER BY deal_id FOR UPDATE",
    )
    .bind(departure_id)
    .bind(deal_ids)
    .fetch_all(&mut *conn)
    .await?;
    if rows.is_empty() {
        return Ok(HashMap::new());
    }
    let mut rows = rows
        .into_iter()
        .map(|(deal_id, content, arrived_as)| {
            let context = format!("customers.departure_package_deal:{departure_id}:{deal_id}");
            Ok((deal_id, opened(encryption, &context, &content)?, arrived_as))
        })
        .collect::<Result<Vec<(Uuid, PackagedDeal, Option<Uuid>)>, UseCaseError>>()?;
    let has_rental = rows
        .iter()
        .any(|(_, deal, _)| deal.funnel.as_deref() == Some(FunnelKind::Rent.as_str()));
    // The stages before the deals, as who moves a card. A rental deal has to arrive somewhere, also with the switch off.
    stages::list(conn, to.workspace_id, has_rental).await?;
    sqlx::query("SELECT FROM customers.stages WHERE workspace_id = $1 ORDER BY id FOR UPDATE")
        .bind(to.workspace_id)
        .execute(&mut *conn)
        .await?;
    rows.sort_by_key(|(_, _, arrived_as)| *arrived_as);
    let origin_id = arriving.departed.contact_id;
    let mut arrived = HashMap::new();
    for (deal_id, deal, arrived_as) in rows {
        let new_id = match arrived_as {
            Some(new_id) => {
                sqlx::query(
                    "UPDATE customers.deals SET version = version + 1, updated_at = $3 \
                     WHERE workspace_id = $1 AND id = $2",
                )
                .bind(to.workspace_id)
                .bind(new_id)
                .bind(now)
                .execute(&mut *conn)
                .await?;
                new_id
            }
            None => {
                let new_id = insert_deal(conn, to, &deal, now).await?;
                sqlx::query(
                    "UPDATE customers.departure_package_deals SET arrived_as = $3 \
                     WHERE departure_id = $1 AND deal_id = $2",
                )
                .bind(departure_id)
                .bind(deal_id)
                .bind(new_id)
                .execute(&mut *conn)
                .await?;
                new_id
            }
        };
        let party = (0_i32..)
            .zip(&deal.parties)
            .find(|(_, party)| party.contact_id == origin_id);
        if let Some((position, party)) = party {
            sqlx::query(
                "INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(to.workspace_id)
            .bind(new_id)
            .bind(contact_id)
            .bind(&party.role)
            .bind(position)
            .execute(&mut *conn)
            .await?;
        }
        // What names somebody else waits for them.
        for entry in &deal.history {
            let target = match entry.contact_id() {
                Some(id) if id == origin_id => [Some(contact_id), Some(new_id)],
                None if arrived_as.is_none() => [None, Some(new_id)],
                _ => continue,
            };
            activities::insert_packaged(conn, to.workspace_id, target, to.broker, entry).await?;
        }
        arrived.insert(deal_id, new_id);
    }
    Ok(arrived)
}

/// In the stage with the same name, or in Novo. Never written as closed: those stay in the agency.
async fn insert_deal(
    conn: &mut PgConnection,
    to: Destination,
    deal: &PackagedDeal,
    now: OffsetDateTime,
) -> Result<Uuid, UseCaseError> {
    let id = Uuid::now_v7();
    let stage_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM customers.stages WHERE workspace_id = $1 AND deleted_at IS NULL AND funnel = coalesce($4, 'sale') \
         AND CASE WHEN $2 = 'lost' THEN kind = 'lost' ELSE kind = 'new' OR (kind IN ('open', 'documentation') \
         AND name_key = customers.search_key($3)) END ORDER BY kind = 'new', position LIMIT 1",
    )
    .bind(to.workspace_id)
    .bind(&deal.stage_kind)
    .bind(&deal.stage_name)
    .bind(&deal.funnel)
    .fetch_one(&mut *conn)
    .await?;
    let everything = Scope::everything_in(to.workspace_id);
    let position = places::choose(conn, everything, stage_id, id, Placement::Last).await?;
    sqlx::query(
        "INSERT INTO customers.deals (id, workspace_id, version, stage_id, position, property_title, development, \
         floor_plan, property_use, property_type, value_cents, due_on, loss_reason, created_at, updated_at, simple_stage_since, lost_on) \
         VALUES ($1, $2, 1, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13, $14, $15)",
    )
    .bind(id)
    .bind(to.workspace_id)
    .bind(stage_id)
    .bind(position)
    .bind(&deal.property_title)
    .bind(&deal.development)
    .bind(&deal.floor_plan)
    .bind(&deal.property_use)
    .bind(&deal.property_type)
    .bind(deal.value_cents)
    .bind(deal.due_on)
    .bind(&deal.loss_reason)
    .bind(now)
    .bind(deal.simple_stage_since)
    .bind(deal.lost_on)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) VALUES ($1, $2, $3, 0)",
    )
    .bind(to.workspace_id)
    .bind(id)
    .bind(to.broker)
    .execute(&mut *conn)
    .await?;
    insert_labels(conn, to, ("deal", id), &deal.labels).await?;
    Ok(id)
}

#[derive(Default)]
struct Files {
    document_ids: Vec<Uuid>,
    missing: Vec<String>,
    may_name_others: bool,
    /// The originals that were in the list of everyone of the deal.
    unnamed: Vec<Uuid>,
}

#[derive(sqlx::FromRow)]
struct ArrivingFile {
    id: Uuid,
    document_id: Uuid,
    of_deal_id: Option<Uuid>,
    details: Vec<u8>,
    /// Nobody waits for it: it had no copy, or the operation goes on without it.
    may_be_missing: bool,
}

async fn arrive_files(
    conn: &mut PgConnection,
    encryption: &Encryption,
    arriving: Arriving,
    contact: (Uuid, Uuid),
    (deals, tainted): (&HashMap<Uuid, Uuid>, &HashSet<Uuid>),
    copies: &[ArrivedFile],
    now: OffsetDateTime,
) -> Result<Files, UseCaseError> {
    let (workspace_id, contact_id) = contact;
    let rows: Vec<ArrivingFile> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT f.id, f.document_id, t.deal_id AS of_deal_id, f.details, \
         f.storage_key IS NULL OR {GIVEN_UP} AS may_be_missing \
         FROM customers.departure_package_files f JOIN customers.departure_packages k ON k.id = f.package_id \
         LEFT JOIN customers.contact_documents t ON t.id = f.document_id WHERE k.id = $1 ORDER BY f.id"
    )))
    .bind(arriving.package_id)
    .bind(original_term::loss_decided_until(now))
    .fetch_all(&mut *conn)
    .await?;
    let mut files = Files::default();
    let mut missing_ids = Vec::new();
    for row in rows {
        let ArrivingFile {
            id,
            document_id: original_id,
            of_deal_id,
            details,
            may_be_missing,
        } = row;
        let file = opened_file(encryption, id, &details)?;
        if !file.names_the_customer {
            files.unnamed.push(original_id);
            // The copy already made is for the cleanup of the account.
            if of_deal_id
                .or(file.deal_id)
                .is_some_and(|id| tainted.contains(&id))
            {
                continue;
            }
        }
        let copy = copies.iter().find(|copy| copy.packed_id == id);
        if copy.is_none() && may_be_missing {
            // Who does not read documents reads the history.
            let text = "Um arquivo não foi encontrado".into();
            note(conn, workspace_id, contact_id, text, now).await?;
            files.missing.push(file.file_name);
            missing_ids.push(original_id);
            continue;
        }
        let copy = copy.ok_or_else(|| UseCaseError::Conflict("package file".into()))?;
        let deal_id = file.deal_id.and_then(|id| deals.get(&id));
        sqlx::query(
            "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, deal_id, kind, file_name, \
             storage_key, content_type, size_bytes, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(copy.document_id)
        .bind(workspace_id)
        .bind((file.names_the_customer || deal_id.is_none()).then_some(contact_id))
        .bind(deal_id)
        .bind(file.kind)
        .bind(file.file_name)
        .bind(&copy.storage_key)
        .bind(file.content_type)
        .bind(file.size_bytes)
        .bind(file.created_at)
        .bind(now)
        .execute(&mut *conn)
        .await?;
        files.document_ids.push(copy.document_id);
        files.may_name_others |= file.may_name_others;
    }
    // A decision about a file that was found, or about an arrival undone by a restore, would cover another loss.
    sqlx::query(
        "UPDATE customers.departure_losses SET ended_at = $4 WHERE departure_id = $1 AND contact_id = $2 \
         AND ended_at IS NULL AND (document_id IS NULL OR document_id <> ALL ($3))",
    )
    .bind(arriving.departed.departure_id)
    .bind(arriving.departed.contact_id)
    .bind(&missing_ids)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    Ok(files)
}

/// In the history of the customer, by nobody.
async fn note(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    text: String,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let data = ActivityData {
        author_id: None,
        occurred_at: now,
        content: ActivityContent::Record {
            target: ActivityTarget::Contact(contact_id),
            kind: RecordKind::Note,
            text: Some(text),
            amount_cents: None,
            proposal: None,
        },
    };
    activities::insert(
        conn,
        &Activity::restore(Uuid::now_v7(), workspace_id, 1, data),
    )
    .await
}

/// The lists of the departure stay, with what the broker had recorded: after a restore the copy runs again
/// from them. They go with the original. Answers the files to delete.
async fn empty(
    conn: &mut PgConnection,
    arriving: Arriving,
    unnamed: &[Uuid],
    now: OffsetDateTime,
) -> Result<Vec<String>, UseCaseError> {
    let departed = arriving.departed;
    sqlx::query(
        "UPDATE customers.departure_packages SET content = NULL, arrived_at = $2 WHERE id = $1",
    )
    .bind(arriving.package_id)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM customers.departure_package_fields WHERE package_id = $1")
        .bind(arriving.package_id)
        .execute(&mut *conn)
        .await?;
    let keys: Vec<Option<String>> = sqlx::query_scalar(
        "DELETE FROM customers.departure_package_files WHERE package_id = $1 RETURNING storage_key",
    )
    .bind(arriving.package_id)
    .fetch_all(&mut *conn)
    .await?;
    // It arrived with this customer, so it does not go again with another one of the deal.
    sqlx::query(
        "DELETE FROM customers.departure_files WHERE workspace_id = $1 AND departure_id = $2 \
         AND contact_id <> $3 AND document_id = ANY ($4)",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .bind(unnamed)
    .execute(&mut *conn)
    .await?;
    finish_deals(conn, departed.workspace_id, departed.contact_id).await?;
    Ok(keys.into_iter().flatten().collect())
}
