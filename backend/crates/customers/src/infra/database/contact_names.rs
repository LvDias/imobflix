use shared_kernel::{Actor, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::contacts::STILL_STORED;
use super::scope::sees_contact;
use crate::application::scope::Scope;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct NamedContact {
    pub id: Uuid,
    pub name: String,
    pub whatsapp: String,
    pub is_company: bool,
    pub is_removed: bool,
    pub is_seen: bool,
}

/// By name. A removed one comes too, but never an anonymized or a merged one.
pub async fn contact_names(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<Vec<NamedContact>, UseCaseError> {
    names(pool, actor, ids, false).await
}

/// As `contact_names`, for the people of a record that the actor reads whole: in an agency, also the
/// customers of another broker, whose id the caller never answers. Who left with a broker is not here.
pub async fn contact_names_in_record(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<Vec<NamedContact>, UseCaseError> {
    names(pool, actor, ids, actor.agency_member_id().is_some()).await
}

async fn names(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
    has_unseen: bool,
) -> Result<Vec<NamedContact>, UseCaseError> {
    actor.require("customer:read")?;
    let scope = Scope::from(actor);
    let sees = sees_contact("contacts", 3);
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT id, name, whatsapp, contact_type = 'company' AS is_company, \
         deleted_at IS NOT NULL AS is_removed, \
         coalesce({sees}, FALSE) AS is_seen FROM customers.contacts \
         WHERE workspace_id = $1 AND id = ANY ($2) AND {STILL_STORED} \
         AND ({sees} OR ($4 AND transferred_at IS NULL)) ORDER BY name_key, id"
    )))
    .bind(scope.workspace_id())
    .bind(ids)
    .bind(scope.only_member())
    .bind(has_unseen)
    .fetch_all(pool)
    .await?)
}

/// The registered customers that the actor sees with `text` in the name, compared as in the list of customers. Nobody
/// for who does not read customers.
pub async fn contacts_named(
    pool: &PgPool,
    actor: &Actor,
    text: &str,
) -> Result<Vec<Uuid>, UseCaseError> {
    if actor.require("customer:read").is_err() {
        return Ok(Vec::new());
    }
    let scope = Scope::from(actor);
    let sees = sees_contact("c", 3);
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT c.id FROM customers.contacts c WHERE c.workspace_id = $1 AND c.deleted_at IS NULL \
         AND {STILL_STORED} AND strpos(c.name_key, (SELECT customers.search_key($2))) > 0 AND {sees}"
    )))
    .bind(scope.workspace_id())
    .bind(text)
    .bind(scope.only_member())
    .fetch_all(pool)
    .await?)
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct HeldContact {
    pub id: Uuid,
    /// Who brought them, when it was a broker.
    pub owner_member_id: Option<Uuid>,
    /// Only by `hold_for_rental`: a request to erase them is open, and it is not the actor who decides it.
    #[sqlx(default)]
    pub is_asked_to_be_erased: bool,
    /// Only by `hold_for_rental`: by a held deal, after their broker left.
    #[sqlx(default)]
    pub is_retained: bool,
}

/// Until the transaction ends, none of the answered ones can be removed, merged or anonymized, nor change
/// who brought them. Who already was is left out, and so is one of `seen` that the actor does not see. In
/// `referred` the caller already knows who they are by a record that the actor reads whole. All in one
/// statement, by id: a second one could wait for who waits for the first.
pub async fn hold_contacts(
    conn: &mut PgConnection,
    actor: &Actor,
    seen: &[Uuid],
    referred: &[Uuid],
) -> Result<Vec<HeldContact>, UseCaseError> {
    let scope = Scope::from(actor);
    let sees = sees_contact("contacts", 3);
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT id, owner_member_id FROM customers.contacts \
         WHERE workspace_id = $1 AND deleted_at IS NULL AND ((id = ANY ($2) AND {sees}) \
         OR (id = ANY ($4) AND transferred_at IS NULL)) ORDER BY id FOR SHARE"
    )))
    .bind(scope.workspace_id())
    .bind(seen)
    .bind(scope.only_member())
    .bind(referred)
    .fetch_all(conn)
    .await?)
}

/// Somebody whom a record of another module names, with what may keep it from changing side.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct NamedInRecord {
    pub id: Uuid,
    pub owner_member_id: Option<Uuid>,
    pub is_asked_to_be_erased: bool,
    /// By a held deal, after their broker left.
    pub is_retained: bool,
}

/// All of these, also the removed ones, the ones who left and the ones that nobody asked whether the actor sees: the
/// caller tells nobody what it finds. With `is_held` they are held as by `hold_contacts`, all in one statement,
/// by id, and only then read.
pub async fn read_named_in_record(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: &[Uuid],
    is_held: bool,
) -> Result<Vec<NamedInRecord>, UseCaseError> {
    if is_held {
        sqlx::query(
            "SELECT 1 FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2) \
             ORDER BY id FOR SHARE",
        )
        .bind(workspace_id)
        .bind(ids)
        .execute(&mut *conn)
        .await?;
    }
    Ok(sqlx::query_as(
        "SELECT c.id, c.owner_member_id, \
         EXISTS (SELECT 1 FROM customers.erasure_requests e WHERE e.workspace_id = c.workspace_id \
         AND e.contact_id = c.id AND e.status = 'open') AS is_asked_to_be_erased, \
         EXISTS (SELECT 1 FROM customers.departure_contacts d WHERE d.workspace_id = c.workspace_id \
         AND d.contact_id = c.id AND d.left_at IS NULL) AS is_retained \
         FROM customers.contacts c WHERE c.workspace_id = $1 AND c.id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// As `hold_contacts`, for who enters a rental. It keeps their data, so while a request to erase is open
/// only an owner or an admin who did not bring the customer adds them, and nobody adds one that a held deal
/// keeps after their broker left. Whoever opens a request or leaves waits for these same customers. One of
/// `seen` in either case is answered with it, and the caller refuses the list where they are. One of
/// `referred` is left out, because the actor does not see them and is told of neither.
pub async fn hold_for_rental(
    conn: &mut PgConnection,
    actor: &Actor,
    seen: &[Uuid],
    referred: &[Uuid],
) -> Result<Vec<HeldContact>, UseCaseError> {
    let mut held = hold_contacts(conn, actor, seen, referred).await?;
    let member = Scope::from(actor).agency_member();
    let manager_id = member.filter(|who| who.is_manager).map(|who| who.id);
    let kept: Vec<(Uuid, bool, bool)> = sqlx::query_as(
        "SELECT c.id, EXISTS (SELECT 1 FROM customers.erasure_requests e WHERE e.workspace_id = $1 \
         AND e.contact_id = c.id AND e.status = 'open' AND ($3::uuid IS NULL OR e.broker_member_id = $3)), \
         EXISTS (SELECT 1 FROM customers.departure_contacts d WHERE d.workspace_id = $1 \
         AND d.contact_id = c.id AND d.left_at IS NULL) \
         FROM customers.contacts c WHERE c.workspace_id = $1 AND c.id = ANY ($2)",
    )
    .bind(actor.workspace_id())
    .bind(held.iter().map(|contact| contact.id).collect::<Vec<_>>())
    .bind(manager_id)
    .fetch_all(conn)
    .await?;
    for contact in &mut held {
        if let Some((_, is_asked, is_retained)) = kept.iter().find(|(id, ..)| *id == contact.id) {
            contact.is_asked_to_be_erased = *is_asked;
            contact.is_retained = *is_retained;
        }
    }
    held.retain(|contact| {
        !(contact.is_asked_to_be_erased || contact.is_retained) || seen.contains(&contact.id)
    });
    Ok(held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{actor, insert_contact};

    #[sqlx::test(migrations = "./migrations")]
    async fn a_company_is_told_from_a_person(pool: PgPool) {
        let broker = actor(Uuid::now_v7(), &["customer:read"]);
        let person = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
        let company = insert_contact(&pool, broker.workspace_id(), "Empresa Inventada").await;
        sqlx::query("UPDATE customers.contacts SET contact_type = 'company' WHERE id = $1")
            .bind(company.id())
            .execute(&pool)
            .await
            .unwrap();
        let ids = [person.id(), company.id()];
        let named = contact_names(&pool, &broker, &ids).await.unwrap();
        let kinds: Vec<_> = named.iter().map(|one| (one.id, one.is_company)).collect();
        assert_eq!(kinds, [(person.id(), false), (company.id(), true)]);
    }
}
