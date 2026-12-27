use std::collections::HashMap;

use shared_kernel::{Document, DocumentType, Encryption, UseCaseError, clock};
use sqlx::postgres::PgArguments;
use sqlx::query::Query;
use sqlx::{Connection, PgConnection, Postgres};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::data_facts;
use super::owner_notices::{self, Notice};
use super::ownership_requests::add_history;
use super::scope::sees_contact;
use super::stored;
use crate::application::audit::changed_contact_fields;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Address, Contact, ContactData, HistoryChange, OwnerNoticeKind};
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, Email, LeadSource, LegalBasis, MaritalStatus, Origin, Rg, WhatsApp,
};

const SELECT: &str = "SELECT id, workspace_id, version, contact_type, name, whatsapp, email, document_type, \
     document, rg, rg_issuer, birth_date, marital_status, profession, zip_code, street, street_number, \
     complement, district, city, state, profiles, notes, first_contact_on, source, legal_basis, \
     external_reference FROM customers.contacts WHERE workspace_id = $1";

const DOCUMENT_UNIQUE: [&str; 3] = [
    "contacts_document_without_ownership_unique",
    "contacts_document_of_broker_unique",
    "contacts_document_of_agency_unique",
];

#[derive(sqlx::FromRow)]
struct ContactRow {
    id: Uuid,
    workspace_id: Uuid,
    contact_type: String,
    name: String,
    whatsapp: String,
    email: Option<String>,
    document_type: Option<String>,
    document: Option<String>,
    rg: Option<Vec<u8>>,
    rg_issuer: Option<String>,
    birth_date: Option<Date>,
    marital_status: Option<String>,
    profession: Option<String>,
    zip_code: Option<String>,
    street: Option<String>,
    street_number: Option<String>,
    complement: Option<String>,
    district: Option<String>,
    city: Option<String>,
    state: Option<String>,
    profiles: Vec<String>,
    notes: Option<String>,
    first_contact_on: Date,
    source: Option<String>,
    legal_basis: String,
    external_reference: Option<String>,
    version: i64,
}

impl ContactRow {
    fn into_contact(self, encryption: &Encryption) -> Result<Contact, UseCaseError> {
        let document = self
            .document_type
            .zip(self.document)
            .map(|(document_type, number)| {
                stored(
                    "contacts.document_type",
                    DocumentType::parse(&document_type),
                )
                .map(|document_type| Document::restore(document_type, number))
            })
            .transpose()?;
        let rg = self
            .rg
            .map(|rg| encryption.decrypt(&rg_context(self.id), &rg))
            .transpose()?
            .map(Rg::restore);
        let data = ContactData {
            contact_type: stored(
                "contacts.contact_type",
                ContactType::parse(&self.contact_type),
            )?,
            name: self.name,
            whatsapp: WhatsApp::restore(self.whatsapp),
            email: self.email.map(Email::restore),
            document,
            rg,
            rg_issuer: self.rg_issuer,
            birth_date: self.birth_date,
            marital_status: self
                .marital_status
                .map(|value| stored("contacts.marital_status", MaritalStatus::parse(&value)))
                .transpose()?,
            profession: self.profession,
            address: Address {
                zip_code: self.zip_code,
                street: self.street,
                number: self.street_number,
                complement: self.complement,
                district: self.district,
                city: self.city,
                state: self.state,
            },
            profiles: self
                .profiles
                .iter()
                .map(|value| stored("contacts.profiles", ContactProfile::parse(value)))
                .collect::<Result<_, _>>()?,
            notes: self.notes,
            first_contact_on: self.first_contact_on,
            source: self
                .source
                .map(|value| stored("contacts.source", LeadSource::parse(&value)))
                .transpose()?,
            legal_basis: stored("contacts.legal_basis", LegalBasis::parse(&self.legal_basis))?,
            external_reference: self.external_reference,
        };
        Ok(Contact::restore(
            self.id,
            self.workspace_id,
            self.version,
            data,
        ))
    }
}

fn rg_context(contact_id: Uuid) -> String {
    format!("customers.rg:{contact_id}")
}

pub async fn insert(
    conn: &mut PgConnection,
    encryption: &Encryption,
    contact: &Contact,
    origin: Option<Origin>,
) -> Result<(), UseCaseError> {
    let query = sqlx::query(
        "INSERT INTO customers.contacts (id, workspace_id, version, contact_type, name, whatsapp, email, \
         document_type, document, rg, rg_issuer, birth_date, marital_status, profession, zip_code, street, \
         street_number, complement, district, city, state, profiles, notes, first_contact_on, source, \
         legal_basis, external_reference, ownership, owner_member_id, assignee_member_id, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, \
         $21, $22, $23, $24, $25, $26, $27, $28, $29, $30, now(), now())",
    );
    let registered_by = origin.and_then(Origin::registered_by);
    bind_contact(query, encryption, contact)?
        .bind(origin.map(|origin| origin.ownership().as_str()))
        .bind(origin.and_then(Origin::owner_member_id))
        .bind(registered_by)
        .execute(&mut *conn)
        .await
        .map_err(document_taken)?;
    if let Some(member_id) = registered_by {
        data_facts::record_new(conn, contact, member_id).await?;
    }
    Ok(())
}

pub async fn update(
    conn: &mut PgConnection,
    encryption: &Encryption,
    scope: Scope,
    before: &Contact,
    after: &Contact,
) -> Result<(), UseCaseError> {
    refuse_document_of_another(conn, scope, before, after).await?;
    update_row(conn, encryption, before, after).await?;
    let Some(member_id) = scope.agency_member_id() else {
        return Ok(());
    };
    data_facts::record_changes(conn, encryption, member_id, before, after).await?;
    let fields = changed_contact_fields(before, after);
    if fields.is_empty() {
        return Ok(());
    }
    let notice = Notice {
        fields: &fields,
        previous: Some((encryption, owner_notices::lost([before], after))),
        ..Notice::default()
    };
    let (id, kind) = (after.id(), OwnerNoticeKind::ContactEdited);
    if owner_notices::tell_owner(conn, scope, id, kind, notice, clock::now()).await? {
        let change = HistoryChange::ContactEdited {
            contact_id: id,
            fields,
        };
        add_history(conn, after.workspace_id(), scope.author_id(), change).await?;
    }
    Ok(())
}

// Before the number meets the unique indexes, which would tell what other customers exist.
async fn refuse_document_of_another(
    conn: &mut PgConnection,
    scope: Scope,
    before: &Contact,
    after: &Contact,
) -> Result<(), UseCaseError> {
    let (old, new) = (before.data(), after.data());
    let Some(me) = scope.only_member() else {
        return Ok(());
    };
    if old.document == new.document && old.contact_type == new.contact_type {
        return Ok(());
    }
    let owner: Option<Option<Uuid>> = sqlx::query_scalar(
        "SELECT owner_member_id FROM customers.contacts WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(scope.workspace_id())
    .bind(before.id())
    .fetch_optional(conn)
    .await?;
    if owner.flatten().is_some_and(|owner| owner != me) {
        return Err(UseCaseError::Refused(
            "Só quem trouxe o cliente, o titular ou um administrador preenche o CPF ou CNPJ."
                .into(),
        ));
    }
    Ok(())
}

pub async fn update_row(
    conn: &mut PgConnection,
    encryption: &Encryption,
    before: &Contact,
    after: &Contact,
) -> Result<(), UseCaseError> {
    let query = sqlx::query(
        "UPDATE customers.contacts SET version = $3, contact_type = $4, name = $5, whatsapp = $6, \
         email = $7, document_type = $8, document = $9, rg = $10, rg_issuer = $11, birth_date = $12, \
         marital_status = $13, profession = $14, zip_code = $15, street = $16, street_number = $17, \
         complement = $18, district = $19, city = $20, state = $21, profiles = $22, notes = $23, \
         first_contact_on = $24, source = $25, legal_basis = $26, external_reference = $27, \
         updated_at = now() \
         WHERE id = $1 AND workspace_id = $2 AND version = $28 AND deleted_at IS NULL",
    );
    let updated = bind_contact(query, encryption, after)?
        .bind(before.version())
        .execute(conn)
        .await
        .map_err(document_taken)?;
    if updated.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("contact".into()));
    }
    Ok(())
}

fn bind_contact<'q>(
    query: Query<'q, Postgres, PgArguments>,
    encryption: &Encryption,
    contact: &'q Contact,
) -> Result<Query<'q, Postgres, PgArguments>, UseCaseError> {
    let data = contact.data();
    let rg = data
        .rg
        .as_ref()
        .map(|rg| encryption.encrypt(&rg_context(contact.id()), rg.number()))
        .transpose()?;
    let profiles: Vec<&str> = data.profiles.iter().map(|value| value.as_str()).collect();
    let document_type = data
        .document
        .as_ref()
        .map(|document| document.document_type().as_str());
    Ok(query
        .bind(contact.id())
        .bind(contact.workspace_id())
        .bind(contact.version())
        .bind(data.contact_type.as_str())
        .bind(&data.name)
        .bind(data.whatsapp.as_e164())
        .bind(data.email.as_ref().map(Email::address))
        .bind(document_type)
        .bind(data.document.as_ref().map(Document::number))
        .bind(rg)
        .bind(&data.rg_issuer)
        .bind(data.birth_date)
        .bind(data.marital_status.map(MaritalStatus::as_str))
        .bind(&data.profession)
        .bind(&data.address.zip_code)
        .bind(&data.address.street)
        .bind(&data.address.number)
        .bind(&data.address.complement)
        .bind(&data.address.district)
        .bind(&data.address.city)
        .bind(&data.address.state)
        .bind(profiles)
        .bind(&data.notes)
        .bind(data.first_contact_on)
        .bind(data.source.map(LeadSource::as_str))
        .bind(data.legal_basis.as_str())
        .bind(&data.external_reference))
}

pub fn document_taken(error: sqlx::Error) -> UseCaseError {
    match &error {
        sqlx::Error::Database(database)
            if database
                .constraint()
                .is_some_and(|name| DOCUMENT_UNIQUE.contains(&name)) =>
        {
            UseCaseError::validation("document", "Este documento já está em outro cadastro.")
        }
        _ => error.into(),
    }
}

pub async fn find(
    conn: &mut PgConnection,
    encryption: &Encryption,
    scope: Scope,
    id: Uuid,
) -> Result<Option<Contact>, UseCaseError> {
    find_where(conn, encryption, scope, id, "deleted_at IS NULL").await
}

/// The ones of `ids` that `find` would give, by id.
pub async fn find_all(
    conn: &mut PgConnection,
    encryption: &Encryption,
    scope: Scope,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Contact>, UseCaseError> {
    let sees = sees_contact("contacts", 3);
    let sql = format!("{SELECT} AND id = ANY ($2) AND deleted_at IS NULL AND {sees}");
    sqlx::query_as::<_, ContactRow>(sqlx::AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(ids)
        .bind(scope.only_member())
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(|row| Ok((row.id, row.into_contact(encryption)?)))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    Update,
    /// Lets others write rows that point to the customer.
    NoKeyUpdate,
}

/// Removed from the screens, but with the data still stored. A merged one goes with the other.
pub const STILL_STORED: &str = "merged_into_id IS NULL AND anonymized_at IS NULL";

pub async fn find_even_removed(
    conn: &mut PgConnection,
    encryption: &Encryption,
    scope: Scope,
    id: Uuid,
) -> Result<Option<Contact>, UseCaseError> {
    find_where(conn, encryption, scope, id, STILL_STORED).await
}

/// No screen sees them any more, so no scope says who may.
pub async fn find_who_left(
    conn: &mut PgConnection,
    encryption: &Encryption,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<Contact>, UseCaseError> {
    let sql = format!("{SELECT} AND id = $2 AND transferred_at IS NOT NULL AND {STILL_STORED}");
    sqlx::query_as::<_, ContactRow>(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .map(|row| row.into_contact(encryption))
        .transpose()
}

async fn find_where(
    conn: &mut PgConnection,
    encryption: &Encryption,
    scope: Scope,
    id: Uuid,
    condition: &str,
) -> Result<Option<Contact>, UseCaseError> {
    let sees = sees_contact("contacts", 3);
    let sql = format!("{SELECT} AND id = $2 AND {condition} AND {sees}");
    sqlx::query_as::<_, ContactRow>(sqlx::AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(id)
        .bind(scope.only_member())
        .fetch_optional(conn)
        .await?
        .map(|row| row.into_contact(encryption))
        .transpose()
}

/// The next ones by id, for the file of the whole account. `condition` names the table as `contacts`.
pub async fn list_after(
    conn: &mut PgConnection,
    encryption: &Encryption,
    workspace_id: Uuid,
    after: Uuid,
    limit: i64,
    condition: &str,
) -> Result<Vec<Contact>, UseCaseError> {
    let sql = format!("{SELECT} AND id > $2 AND {condition} ORDER BY id LIMIT $3");
    sqlx::query_as::<_, ContactRow>(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(after)
        .bind(limit)
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(|row| row.into_contact(encryption))
        .collect()
}

pub async fn list_merged_into(
    conn: &mut PgConnection,
    encryption: &Encryption,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Vec<Contact>, UseCaseError> {
    let sql = format!("{SELECT} AND merged_into_id = $2 ORDER BY id");
    sqlx::query_as::<_, ContactRow>(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(id)
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(|row| row.into_contact(encryption))
        .collect()
}

pub async fn find_anonymized(
    conn: &mut PgConnection,
    encryption: &Encryption,
    scope: Scope,
    id: Uuid,
) -> Result<Option<(Contact, OffsetDateTime)>, UseCaseError> {
    let workspace_id = scope.workspace_id();
    let sees = sees_contact("contacts", 3);
    let anonymized_at: Option<OffsetDateTime> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT anonymized_at FROM customers.contacts WHERE workspace_id = $1 AND id = $2 \
         AND anonymized_at IS NOT NULL AND merged_into_id IS NULL AND {sees}"
    )))
    .bind(workspace_id)
    .bind(id)
    .bind(scope.only_member())
    .fetch_optional(&mut *conn)
    .await?;
    let Some(anonymized_at) = anonymized_at else {
        return Ok(None);
    };
    let sql = format!("{SELECT} AND id = $2");
    sqlx::query_as::<_, ContactRow>(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .map(|row| Ok((row.into_contact(encryption)?, anonymized_at)))
        .transpose()
}

/// These customers and every record merged into them, in one statement by id. A write that also changes the merged ones
/// calls it before it holds any of them. After waiting for a merge there is one more record: it lets them go and starts
/// again, because taking that one now could be out of the order.
pub async fn hold_with_merged(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: &[Uuid],
    strength: Strength,
) -> Result<(), UseCaseError> {
    let whole = "SELECT id FROM customers.contacts \
         WHERE workspace_id = $1 AND (id = ANY ($2) OR merged_into_id = ANY ($2)) ORDER BY id";
    let holding = match strength {
        Strength::Update => format!("{whole} FOR UPDATE"),
        Strength::NoKeyUpdate => format!("{whole} FOR NO KEY UPDATE"),
    };
    loop {
        let mut attempt = conn.begin().await?;
        let held: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(holding.as_str()))
            .bind(workspace_id)
            .bind(ids)
            .fetch_all(&mut *attempt)
            .await?;
        let now: Vec<Uuid> = sqlx::query_scalar(whole)
            .bind(workspace_id)
            .bind(ids)
            .fetch_all(&mut *attempt)
            .await?;
        if now.iter().all(|id| held.contains(id)) {
            attempt.commit().await?;
            return Ok(());
        }
        attempt.rollback().await?;
    }
}

pub async fn hold(conn: &mut PgConnection, scope: Scope, ids: &[Uuid]) -> Result<(), UseCaseError> {
    let sees = sees_contact("contacts", 3);
    let held: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2) \
         AND deleted_at IS NULL AND {sees} ORDER BY id FOR SHARE"
    )))
    .bind(scope.workspace_id())
    .bind(ids)
    .bind(scope.only_member())
    .fetch_all(conn)
    .await?;
    if ids.iter().all(|id| held.contains(id)) {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("contact"))
    }
}

pub async fn hold_parties(
    conn: &mut PgConnection,
    scope: Scope,
    before: &[Uuid],
    after: &[Uuid],
) -> Result<(), UseCaseError> {
    let sees = sees_contact("contacts", 3);
    let held: Vec<(Uuid, bool, bool, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT id, deleted_at IS NULL, anonymized_at IS NOT NULL, coalesce({sees}, false) \
         FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2) ORDER BY id FOR SHARE"
    )))
    .bind(scope.workspace_id())
    .bind([before, after].concat())
    .bind(scope.only_member())
    .fetch_all(conn)
    .await?;
    let may_be_in = |id: &Uuid| {
        held.iter().any(|(held, is_live, is_anonymized, is_seen)| {
            let was_in = before.contains(id);
            held == id && ((*is_live && (*is_seen || was_in)) || (*is_anonymized && was_in))
        })
    };
    if after.iter().all(may_be_in) {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("contact"))
    }
}

pub async fn is_brought_by_another(
    conn: &mut PgConnection,
    scope: Scope,
    id: Uuid,
) -> Result<bool, UseCaseError> {
    let owner: Option<Option<Uuid>> = sqlx::query_scalar(
        "SELECT owner_member_id FROM customers.contacts WHERE workspace_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(scope.workspace_id())
    .bind(id)
    .fetch_optional(conn)
    .await?;
    Ok(owner
        .flatten()
        .is_some_and(|owner| scope.agency_member_id() != Some(owner)))
}

/// Removed by a broker before leaving: it stayed in the agency, and nobody is left to contest.
/// One with a request already running still waits for it.
pub const LEFT_BEHIND: &str = "(contacts.deleted_at IS NOT NULL \
     AND EXISTS (SELECT FROM customers.departures gone WHERE gone.workspace_id = contacts.workspace_id \
     AND gone.member_id = contacts.owner_member_id) \
     AND NOT EXISTS (SELECT FROM customers.departure_contacts listed \
     WHERE listed.workspace_id = contacts.workspace_id AND listed.contact_id = contacts.id) \
     AND NOT EXISTS (SELECT FROM customers.erasure_requests r WHERE r.workspace_id = contacts.workspace_id \
     AND r.contact_id = contacts.id AND r.status = 'open'))";

pub async fn is_left_behind(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<bool, UseCaseError> {
    let found: Option<bool> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT {LEFT_BEHIND} FROM customers.contacts WHERE workspace_id = $1 AND id = $2"
    )))
    .bind(workspace_id)
    .bind(id)
    .fetch_optional(conn)
    .await?;
    Ok(found.unwrap_or(false))
}

/// Erasing the whole customer takes a request, which who brought it may contest.
pub async fn takes_a_request(
    conn: &mut PgConnection,
    scope: Scope,
    id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(is_brought_by_another(conn, scope, id).await?
        && !is_left_behind(conn, scope.workspace_id(), id).await?)
}

pub async fn hold_unchanged(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    seen: &[(Uuid, i64)],
) -> Result<(), UseCaseError> {
    let ids: Vec<Uuid> = seen.iter().map(|(id, _)| *id).collect();
    let held: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, version FROM customers.contacts \
         WHERE workspace_id = $1 AND id = ANY ($2) AND deleted_at IS NULL ORDER BY id FOR SHARE",
    )
    .bind(workspace_id)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    if seen.iter().all(|contact| held.contains(contact)) {
        Ok(())
    } else {
        Err(UseCaseError::Conflict("contact".into()))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use sqlx::PgPool;

    use super::*;
    use crate::test_support::{encryption, full_contact_data, insert_contact};

    fn contact(workspace_id: Uuid, data: ContactData) -> Contact {
        Contact::new(workspace_id, data, clock::now()).unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_contact_round_trips_only_in_its_workspace_and_the_rg_is_encrypted(pool: PgPool) {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let mut conn = pool.acquire().await.unwrap();
        let full = contact(ana, full_contact_data());
        insert(&mut conn, &encryption(), &full, None).await.unwrap();
        let bare = insert_contact(&pool, ana, "Caio Inventado").await;

        for stored in [&full, &bare] {
            let found = find(
                &mut conn,
                &encryption(),
                Scope::everything_in(ana),
                stored.id(),
            )
            .await
            .unwrap()
            .unwrap();
            assert!(found == *stored);
            assert!(
                find(
                    &mut conn,
                    &encryption(),
                    Scope::everything_in(bia),
                    stored.id()
                )
                .await
                .unwrap()
                .is_none()
            );
            assert!(
                hold(&mut conn, Scope::everything_in(ana), &[stored.id()])
                    .await
                    .is_ok()
            );
            assert!(matches!(
                hold(&mut conn, Scope::everything_in(bia), &[stored.id()]).await,
                Err(UseCaseError::NotFound("contact"))
            ));
        }
        let row: String =
            sqlx::query_scalar("SELECT c::text FROM customers.contacts c WHERE id = $1")
                .bind(full.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let rg = full.data().rg.as_ref().unwrap().number();
        let rg_in_hex: String = rg.bytes().map(|byte| format!("{byte:02x}")).collect();
        assert!(!row.contains(rg) && !row.contains(&rg_in_hex));

        sqlx::query("UPDATE customers.contacts SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            find(
                &mut conn,
                &encryption(),
                Scope::everything_in(ana),
                full.id()
            )
            .await
            .unwrap()
            .is_none()
        );
        assert!(
            hold(&mut conn, Scope::everything_in(ana), &[full.id()])
                .await
                .is_err()
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_document_belongs_to_one_contact_per_workspace_even_at_the_same_time(pool: PgPool) {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let requests: Vec<_> = (0..8)
            .map(|_| {
                let pool = pool.clone();
                let contact = contact(ana, full_contact_data());
                tokio::spawn(async move {
                    let mut conn = pool.acquire().await.unwrap();
                    insert(&mut conn, &encryption(), &contact, None).await
                })
            })
            .collect();
        let mut stored = 0;
        for request in requests {
            match request.await.unwrap() {
                Ok(()) => stored += 1,
                Err(error) => {
                    assert_eq!(error.status().as_u16(), 422);
                    assert_eq!(error.body().error.field.as_deref(), Some("document"));
                }
            }
        }
        assert_eq!(stored, 1);

        let mut conn = pool.acquire().await.unwrap();
        let elsewhere = contact(bia, full_contact_data());
        insert(&mut conn, &encryption(), &elsewhere, None)
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_update_writes_every_field_and_a_stale_version_or_another_workspace_writes_nothing(
        pool: PgPool,
    ) {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let before = insert_contact(&pool, ana, "Caio Inventado").await;
        let after = before.updated(full_contact_data(), clock::now()).unwrap();
        let elsewhere = Contact::restore(before.id(), bia, 1, before.data().clone());
        let moved = Contact::restore(before.id(), bia, 2, full_contact_data());
        let mut conn = pool.acquire().await.unwrap();

        let foreign = update(
            &mut conn,
            &encryption(),
            Scope::everything_in(elsewhere.workspace_id()),
            &elsewhere,
            &moved,
        )
        .await;
        assert!(matches!(foreign, Err(UseCaseError::Conflict(_))));
        update(
            &mut conn,
            &encryption(),
            Scope::everything_in(before.workspace_id()),
            &before,
            &after,
        )
        .await
        .unwrap();
        let stale = before.updated(before.data().clone(), clock::now()).unwrap();
        let stale = update(
            &mut conn,
            &encryption(),
            Scope::everything_in(before.workspace_id()),
            &before,
            &stale,
        )
        .await;
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));

        let stored = find(
            &mut conn,
            &encryption(),
            Scope::everything_in(ana),
            before.id(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(stored == after);
    }
}
