use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::membership;
use super::scope::{names_who_left, sees_contact, sees_deal};
use super::{contacts, deals, stored, targets};
use crate::application::repositories::traits::{
    ContactDocumentRepository, DocumentOwner, MAX_DOCUMENTS,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{ContactDocument, ContactDocumentData};
use crate::enterprise::value_objects::{DocumentKind, FileType};

fn select(scope: Scope) -> String {
    let is_named = names_who_left("d.closed_on IS NOT NULL", scope);
    let (contact, deal) = (sees_contact("c", 3), sees_deal("d", 4));
    format!(
        "SELECT f.id, f.workspace_id, f.contact_id, d.id AS deal_id, f.kind, f.file_name, \
     f.storage_key, f.content_type, f.size_bytes, f.created_at FROM customers.contact_documents f \
     LEFT JOIN customers.deals d \
     ON d.workspace_id = f.workspace_id AND d.id = f.deal_id AND d.deleted_at IS NULL \
     WHERE f.workspace_id = $1 AND f.deleted_at IS NULL \
     AND (f.contact_id IS NOT NULL OR d.id IS NOT NULL) \
     AND CASE WHEN d.id IS NOT NULL THEN {deal} AND ({is_named} OR NOT EXISTS (SELECT 1 FROM customers.contacts gone \
     WHERE gone.workspace_id = f.workspace_id AND gone.id = f.contact_id AND gone.transferred_at IS NOT NULL)) \
     ELSE EXISTS (SELECT 1 FROM customers.contacts c \
     WHERE c.workspace_id = f.workspace_id AND c.id = f.contact_id AND {contact}) END"
    )
}

pub struct PostgresContactDocumentRepository {
    pool: PgPool,
}

impl PostgresContactDocumentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
pub(super) struct ContactDocumentRow {
    id: Uuid,
    workspace_id: Uuid,
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
    kind: String,
    file_name: String,
    storage_key: String,
    content_type: String,
    size_bytes: i64,
    created_at: OffsetDateTime,
}

impl TryFrom<ContactDocumentRow> for ContactDocument {
    type Error = UseCaseError;

    fn try_from(row: ContactDocumentRow) -> Result<Self, UseCaseError> {
        let data = ContactDocumentData {
            contact_id: row.contact_id,
            deal_id: row.deal_id,
            kind: stored("contact_documents.kind", DocumentKind::parse(&row.kind))?,
            file_name: row.file_name,
            file_type: stored(
                "contact_documents.content_type",
                FileType::parse(&row.content_type),
            )?,
            size_bytes: row.size_bytes,
            created_at: row.created_at,
        };
        Ok(Self::restore(
            row.id,
            row.workspace_id,
            row.storage_key,
            data,
        ))
    }
}

async fn hold_room(
    conn: &mut PgConnection,
    scope: Scope,
    document: &ContactDocument,
) -> Result<(), UseCaseError> {
    let workspace_id = document.workspace_id();
    let data = document.data();
    if let Some(contact_id) = data.contact_id {
        let scope = targets::scope_of_contact(conn, scope, contact_id, data.deal_id).await?;
        contacts::hold(conn, scope, &[contact_id]).await?;
    }
    if let Some(deal_id) = data.deal_id {
        deals::hold(conn, scope, deal_id).await?;
    }
    if let (Some(contact_id), Some(deal_id)) = (data.contact_id, data.deal_id) {
        let takes_part: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM customers.deal_parties \
             WHERE workspace_id = $1 AND deal_id = $2 AND contact_id = $3)",
        )
        .bind(workspace_id)
        .bind(deal_id)
        .bind(contact_id)
        .fetch_one(&mut *conn)
        .await?;
        if !takes_part {
            return Err(UseCaseError::validation(
                "deal_id",
                "Este cliente não participa deste negócio.",
            ));
        }
    }
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('customers.contact_documents:' || $1::text, 0))",
    )
    .bind(workspace_id)
    .execute(&mut *conn)
    .await?;
    let full: bool = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM customers.contact_documents \
                 WHERE workspace_id = $1 AND contact_id = $2 AND deleted_at IS NULL) >= $4 \
             OR (SELECT count(*) FROM customers.contact_documents \
                 WHERE workspace_id = $1 AND deal_id = $3 AND deleted_at IS NULL) >= $4",
    )
    .bind(workspace_id)
    .bind(data.contact_id)
    .bind(data.deal_id)
    .bind(MAX_DOCUMENTS)
    .fetch_one(conn)
    .await?;
    if full {
        return Err(UseCaseError::validation(
            "file",
            "Já são 50 arquivos aqui. Remova algum antes de enviar outro.",
        ));
    }
    Ok(())
}

async fn refuse_file_of_owner(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    member_id: Uuid,
) -> Result<(), UseCaseError> {
    let is_of_owner: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM customers.contact_documents f \
         JOIN customers.contacts c ON c.workspace_id = f.workspace_id AND c.owner_member_id = f.sender_member_id \
         WHERE f.workspace_id = $1 AND f.id = $2 AND f.sender_member_id <> $3 \
         AND (c.id = f.contact_id OR (f.contact_id IS NULL AND EXISTS (SELECT 1 FROM customers.deal_parties p \
         WHERE p.workspace_id = f.workspace_id AND p.deal_id = f.deal_id AND p.contact_id = c.id))))",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(member_id)
    .fetch_one(conn)
    .await?;
    if is_of_owner {
        return Err(UseCaseError::Refused(
            "Quem trouxe este cliente enviou este arquivo. Só essa pessoa pode remover.".into(),
        ));
    }
    Ok(())
}

#[async_trait]
impl ContactDocumentRepository for PostgresContactDocumentRepository {
    async fn check_room(
        &self,
        scope: Scope,
        document: &ContactDocument,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        hold_room(&mut tx, scope, document).await?;
        tx.rollback().await?;
        Ok(())
    }

    async fn register(
        &self,
        scope: Scope,
        document: &ContactDocument,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        hold_room(&mut tx, scope, document).await?;
        let data = document.data();
        sqlx::query(
            "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, deal_id, kind, \
             file_name, storage_key, content_type, size_bytes, created_at, updated_at, sender_member_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10, $11)",
        )
        .bind(document.id())
        .bind(document.workspace_id())
        .bind(data.contact_id)
        .bind(data.deal_id)
        .bind(data.kind.as_str())
        .bind(&data.file_name)
        .bind(document.storage_key())
        .bind(data.file_type.as_str())
        .bind(data.size_bytes)
        .bind(data.created_at)
        .bind(scope.agency_member_id())
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<ContactDocument>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let sql = format!("{} AND f.id = $2", select(scope));
        sqlx::query_as::<_, ContactDocumentRow>(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .bind(scope.only_member())
            .bind(scope.only_user())
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn list(
        &self,
        scope: Scope,
        owner: DocumentOwner,
    ) -> Result<Vec<ContactDocument>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let (filter, id) = match owner {
            DocumentOwner::Contact(id) => ("f.contact_id = $2", id),
            DocumentOwner::Deal(id) => ("d.id = $2", id),
        };
        let sql = format!(
            "{} AND {filter} ORDER BY f.created_at DESC, f.id DESC",
            select(scope)
        );
        sqlx::query_as::<_, ContactDocumentRow>(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .bind(scope.only_member())
            .bind(scope.only_user())
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(TryInto::try_into)
            .collect()
    }

    async fn remove(&self, scope: Scope, id: Uuid, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        if let Some(member_id) = scope.agency_member_id() {
            refuse_file_of_owner(&mut tx, workspace_id, id, member_id).await?;
        }
        let removed = sqlx::query(
            "UPDATE customers.contact_documents SET file_name = '', deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("contact document"));
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        outbox::publish(&mut conn, &audit).await
    }

    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT workspace_id FROM customers.contacts \
                 UNION SELECT workspace_id FROM customers.erased_accounts",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    async fn departed_user_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(
            sqlx::query_scalar("SELECT DISTINCT user_id FROM customers.departures")
                .fetch_all(&self.pool)
                .await?,
        )
    }

    async fn keys_in_use(
        &self,
        workspace_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT storage_key FROM customers.contact_documents \
             WHERE workspace_id = $1 AND storage_key = ANY ($2) AND deleted_at IS NULL \
             UNION ALL SELECT attachment_key FROM customers.erasure_requests \
             WHERE workspace_id = $1 AND attachment_key = ANY ($2)",
        )
        .bind(workspace_id)
        .bind(keys)
        .fetch_all(&self.pool)
        .await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::{AuditAction, InMemoryStorage, Storage, clock};
    use time::Duration;
    use uuid::{NoContext, Timestamp};

    use super::*;
    use crate::application::audit::contact_document_event;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::usecases::contact_document::clean_up::CleanUpContactDocumentsUseCase;
    use crate::test_support::{actor, insert_contact, insert_deal, member};

    async fn repository(pool: &PgPool) -> PostgresContactDocumentRepository {
        shared_kernel::migrate(pool).await.unwrap();
        PostgresContactDocumentRepository::new(pool.clone())
    }

    fn document(
        workspace_id: Uuid,
        contact_id: Option<Uuid>,
        deal_id: Option<Uuid>,
    ) -> ContactDocument {
        let data = ContactDocumentData {
            contact_id,
            deal_id,
            kind: DocumentKind::ProofOfAddress,
            file_name: "conta-inventada.pdf".into(),
            file_type: FileType::Pdf,
            size_bytes: 9,
            created_at: clock::now(),
        };
        ContactDocument::new(workspace_id, data).unwrap()
    }

    fn event(document: &ContactDocument, action: AuditAction) -> OutboxEvent {
        contact_document_event(&actor(document.workspace_id(), &[]), action, document).unwrap()
    }

    async fn save(
        repository: &PostgresContactDocumentRepository,
        document: &ContactDocument,
    ) -> Result<(), (u16, Option<String>)> {
        let event = event(document, AuditAction::Created);
        let saved = repository
            .register(
                Scope::everything_in(document.workspace_id()),
                document,
                event,
            )
            .await;
        saved.map_err(|error| (error.status().as_u16(), error.body().error.field))
    }

    async fn audits(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_file_is_found_listed_and_removed_only_in_its_workspace(pool: PgPool) {
        let repository = repository(&pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let contact = insert_contact(&pool, ana, "Ana Inventada").await;
        let deal = insert_deal(&pool, &[&contact]).await;
        let (contact_id, deal_id) = (Some(contact.id()), Some(deal.id()));
        let personal = document(ana, contact_id, None);
        let shared = document(ana, contact_id, deal_id);
        let of_the_deal = document(ana, None, deal_id);
        for document in [&personal, &shared, &of_the_deal] {
            save(&repository, document).await.unwrap();
        }
        let of_contact = DocumentOwner::Contact(contact.id());
        let of_deal = DocumentOwner::Deal(deal.id());

        let listed = repository
            .list(Scope::everything_in(ana), of_contact)
            .await
            .unwrap();
        assert_eq!(listed, [shared.clone(), personal.clone()]);
        let listed = repository
            .list(Scope::everything_in(ana), of_deal)
            .await
            .unwrap();
        assert_eq!(listed, [of_the_deal.clone(), shared.clone()]);
        for owner in [of_contact, of_deal] {
            assert_eq!(
                repository
                    .list(Scope::everything_in(bia), owner)
                    .await
                    .unwrap(),
                []
            );
        }
        assert!(
            repository
                .find(Scope::everything_in(bia), shared.id())
                .await
                .unwrap()
                .is_none()
        );
        let foreign = event(&shared, AuditAction::Deleted);
        let foreign = repository
            .remove(Scope::everything_in(bia), shared.id(), foreign)
            .await;
        assert!(matches!(foreign, Err(UseCaseError::NotFound(_))));
        assert_eq!(audits(&pool).await, 3);
        let found = repository
            .find(Scope::everything_in(ana), shared.id())
            .await
            .unwrap();
        assert_eq!(found, Some(shared.clone()));

        let removed = event(&shared, AuditAction::Deleted);
        repository
            .remove(Scope::everything_in(ana), shared.id(), removed)
            .await
            .unwrap();
        assert!(
            repository
                .find(Scope::everything_in(ana), shared.id())
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(audits(&pool).await, 4);
        let name: String =
            sqlx::query_scalar("SELECT file_name FROM customers.contact_documents WHERE id = $1")
                .bind(shared.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(name, "");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_file_only_goes_to_a_live_owner_of_the_workspace_that_takes_part(pool: PgPool) {
        let repository = repository(&pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let buyer = insert_contact(&pool, ana, "Ana Inventada").await;
        let outsider = insert_contact(&pool, ana, "Caio Inventado").await;
        let deal = insert_deal(&pool, &[&buyer]).await;
        let (contact_id, deal_id) = (Some(buyer.id()), Some(deal.id()));

        for (document, status, field) in [
            (document(bia, contact_id, None), 404, None),
            (document(bia, None, deal_id), 404, None),
            (
                document(ana, Some(outsider.id()), deal_id),
                422,
                Some("deal_id"),
            ),
        ] {
            let refused = save(&repository, &document).await.unwrap_err();
            assert_eq!(refused, (status, field.map(str::to_string)));
        }

        let of_the_deal = document(ana, None, deal_id);
        let shared = document(ana, contact_id, deal_id);
        save(&repository, &of_the_deal).await.unwrap();
        save(&repository, &shared).await.unwrap();
        sqlx::query("UPDATE customers.deals SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();

        let gone = save(&repository, &document(ana, None, deal_id)).await;
        assert_eq!(gone.unwrap_err().0, 404);
        assert_eq!(
            repository
                .find(Scope::everything_in(ana), of_the_deal.id())
                .await
                .unwrap(),
            None
        );
        let kept = repository
            .find(Scope::everything_in(ana), shared.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(kept.data().deal_id, None);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn simultaneous_uploads_never_pass_fifty_files(pool: PgPool) {
        let repository = Arc::new(repository(&pool).await);
        let ana = Uuid::now_v7();
        let contact = insert_contact(&pool, ana, "Ana Inventada").await;
        for _ in 0..47 {
            let document = document(ana, Some(contact.id()), None);
            save(&repository, &document).await.unwrap();
        }

        let uploads: Vec<_> = (0..8)
            .map(|_| {
                let repository = repository.clone();
                let document = document(ana, Some(contact.id()), None);
                tokio::spawn(async move { save(&repository, &document).await })
            })
            .collect();
        let mut saved = 0;
        for upload in uploads {
            match upload.await.unwrap() {
                Ok(()) => saved += 1,
                Err(refused) => assert_eq!(refused, (422, Some("file".into()))),
            }
        }

        assert_eq!(saved, 3);
        let one_more = document(ana, Some(contact.id()), None);
        assert!(
            repository
                .check_room(Scope::everything_in(one_more.workspace_id()), &one_more)
                .await
                .is_err()
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_cleanup_deletes_what_nobody_uses_and_never_a_file_in_use(pool: PgPool) {
        let repository = Arc::new(repository(&pool).await);
        let storage = Arc::new(InMemoryStorage::default());
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let old_id = || {
            let sent_at = clock::now() - Duration::days(400);
            let seconds = sent_at.unix_timestamp().unsigned_abs();
            Uuid::new_v7(Timestamp::from_unix(NoContext, seconds, 0))
        };
        let old = |document: ContactDocument| {
            let id = old_id();
            let key = format!("contact-documents/{id}.pdf");
            ContactDocument::restore(id, document.workspace_id(), key, document.data().clone())
        };
        let put = async |workspace_id: Uuid, key: &str| {
            let stored = storage.put(workspace_id, key, vec![1], "application/pdf");
            stored.await.unwrap();
        };
        let mut in_use = Vec::new();
        for workspace_id in [ana, bia] {
            let contact = insert_contact(&pool, workspace_id, "Pessoa Inventada").await;
            let deal = insert_deal(&pool, &[&contact]).await;
            for (contact_id, deal_id) in [(Some(contact.id()), None), (None, Some(deal.id()))] {
                let document = old(document(workspace_id, contact_id, deal_id));
                save(&repository, &document).await.unwrap();
                put(workspace_id, document.storage_key()).await;
                in_use.push(document);
            }
        }
        let removed = old(document(ana, in_use[0].data().contact_id, None));
        save(&repository, &removed).await.unwrap();
        let deleted = event(&removed, AuditAction::Deleted);
        repository
            .remove(Scope::everything_in(ana), removed.id(), deleted)
            .await
            .unwrap();
        let mut proofs = Vec::new();
        for (status, closed_at) in [("open", None), ("applied", Some(clock::now()))] {
            let key = format!("erasure-requests/{}.pdf", old_id());
            sqlx::query(
                "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, \
                 broker_member_id, requested_by_member_id, requested_by_user_id, status, created_at, \
                 contest_until, attachment_key, attachment_sha256, attached_at, attached_by_member_id, \
                 closed_at) VALUES ($1, $2, $3, 'contact', $1, $2, $2, $4, now(), current_date, $5, \
                 decode(repeat('07', 32), 'hex'), now(), $2, $6)",
            )
            .bind(Uuid::now_v7())
            .bind(ana)
            .bind(in_use[0].data().contact_id)
            .bind(status)
            .bind(&key)
            .bind(closed_at)
            .execute(&pool)
            .await
            .unwrap();
            put(ana, &key).await;
            proofs.push(key);
        }
        let of_nobody = format!("erasure-requests/{}.pdf", old_id());
        put(ana, &of_nobody).await;
        let never_saved = format!("contact-documents/{}.pdf", old_id());
        let sending_now = format!("contact-documents/{}.pdf", Uuid::now_v7());
        let of_ana_in_bia = in_use[0].storage_key().to_string();
        for (workspace_id, key) in [
            (ana, removed.storage_key()),
            (ana, &never_saved),
            (ana, &sending_now),
            (bia, &of_ana_in_bia),
        ] {
            put(workspace_id, key).await;
        }

        // Without any customer: what is there came from an arrival that failed.
        let without_customers = Uuid::now_v7();
        let mut owner = member("Caio Inventado", true);
        owner.is_owner = true;
        put(without_customers, &never_saved).await;
        put(without_customers, &sending_now).await;
        sqlx::query(
            "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, \
             left_at) VALUES ($1, $2, $1, $3, $1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(ana)
        .bind(owner.user_id)
        .execute(&pool)
        .await
        .unwrap();
        let members = InMemoryMemberDirectory::default().with(without_customers, owner);
        // Erased whole: nothing but its id says that there was an account.
        let erased = Uuid::now_v7();
        put(erased, &never_saved).await;
        put(erased, &of_nobody).await;
        put(erased, &sending_now).await;
        sqlx::query("INSERT INTO customers.erased_accounts (workspace_id) VALUES ($1)")
            .bind(erased)
            .execute(&pool)
            .await
            .unwrap();
        let unknown = Uuid::now_v7();
        put(unknown, &never_saved).await;

        CleanUpContactDocumentsUseCase::new(repository, Arc::new(members), storage.clone())
            .handle()
            .await
            .unwrap();

        assert!(storage.get(erased, &never_saved).is_none());
        assert!(storage.get(erased, &of_nobody).is_none());
        assert!(storage.get(erased, &sending_now).is_some());
        assert!(storage.get(unknown, &never_saved).is_some());
        assert!(storage.get(without_customers, &never_saved).is_none());
        assert!(storage.get(without_customers, &sending_now).is_some());

        for document in &in_use {
            let kept = storage.get(document.workspace_id(), document.storage_key());
            assert!(kept.is_some(), "{document:?}");
        }
        for proof in &proofs {
            assert!(storage.get(ana, proof).is_some(), "{proof}");
        }
        assert!(storage.get(ana, &of_nobody).is_none());
        assert!(storage.get(ana, &sending_now).is_some());
        assert!(storage.get(ana, removed.storage_key()).is_none());
        assert!(storage.get(ana, &never_saved).is_none());
        assert!(storage.get(bia, &of_ana_in_bia).is_none());
    }
}
