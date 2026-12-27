use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Document, Encryption, OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::erasure::refuse_open_erasure;
use super::membership;
use super::owned_properties::OwnedProperties;
use super::ownership_requests::{self, Cancelled};
use super::referrals::made_by;
use super::scope::sees_contact;
use super::{contacts, data_facts, stored};
use crate::application::repositories::traits::{
    BirthdayContact, CONTACT_IN_USE, CONTACT_IS_HELD, CONTACT_IS_KEPT, CONTACT_OWNS_PROPERTIES,
    ContactFilter, ContactMatch, ContactRecord, ContactRepository, ContactSummary, ContactTerm,
    LabelTag, MATCH_LIMIT, RefusalDetail,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, Email, LeadSource, Origin, WhatsApp,
};

pub struct PostgresContactRepository {
    pool: PgPool,
    encryption: Encryption,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresContactRepository {
    pub fn new(pool: PgPool, encryption: Encryption, properties: Arc<dyn OwnedProperties>) -> Self {
        Self {
            pool,
            encryption,
            properties,
        }
    }
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    id: Uuid,
    contact_type: String,
    name: String,
    whatsapp: String,
    email: Option<String>,
    profiles: Vec<String>,
    first_contact_on: Date,
}

impl SummaryRow {
    fn into_summary(self, labels: Vec<LabelTag>) -> Result<ContactSummary, UseCaseError> {
        Ok(ContactSummary {
            id: self.id,
            contact_type: stored(
                "contacts.contact_type",
                ContactType::parse(&self.contact_type),
            )?,
            name: self.name,
            whatsapp: WhatsApp::restore(self.whatsapp),
            email: self.email.map(Email::restore),
            profiles: self
                .profiles
                .iter()
                .map(|value| stored("contacts.profiles", ContactProfile::parse(value)))
                .collect::<Result<_, _>>()?,
            labels,
            first_contact_on: self.first_contact_on,
        })
    }
}

#[derive(sqlx::FromRow)]
struct MatchRow {
    id: Uuid,
    name: String,
    whatsapp: String,
    email: Option<String>,
    same_whatsapp: bool,
    same_email: bool,
    same_name: bool,
}

#[derive(sqlx::FromRow)]
struct BirthdayRow {
    id: Uuid,
    name: String,
    whatsapp: String,
    birth_date: Date,
    birthday: Date,
}

/// How many values `filtered` takes. The next one of a query is after them.
pub(super) const FILTER_BINDS: u8 = 12;

pub(super) fn filtered() -> String {
    let sees = sees_contact("c", 10);
    let made = made_by("c.id", 10);
    format!(
        "FROM customers.contacts c WHERE c.workspace_id = $1 AND c.deleted_at IS NULL \
     AND ($2::text IS NULL OR strpos(c.name_key, (SELECT customers.search_key($2))) > 0 \
          OR strpos(lower(c.email), lower($2)) > 0 OR strpos(c.whatsapp, $3) > 0) \
     AND (NOT $4 OR c.document = $5 OR c.whatsapp = $6) \
     AND ($7::text IS NULL OR $7 = ANY (c.profiles)) \
     AND ($8::uuid IS NULL OR EXISTS (SELECT 1 FROM customers.contact_labels cl \
          JOIN customers.labels l ON l.workspace_id = cl.workspace_id AND l.id = cl.label_id \
          WHERE cl.workspace_id = c.workspace_id AND cl.contact_id = c.id AND l.id = $8 \
          AND l.deleted_at IS NULL)) \
     AND ($9::text IS NULL OR c.source = $9 OR EXISTS (SELECT 1 FROM customers.leads d \
          WHERE d.workspace_id = c.workspace_id AND d.contact_id = c.id AND d.source = $9 \
          AND d.deleted_at IS NULL)) \
     AND (NOT $11 OR EXISTS (SELECT 1 FROM customers.arrivals a \
          WHERE a.workspace_id = c.workspace_id AND a.contact_id = c.id \
          AND (a.told_at IS NULL OR a.reviewed_at IS NULL))) \
     AND (NOT $12 OR EXISTS (SELECT 1 {made})) AND {sees}"
    )
}

fn birthdays() -> String {
    let sees = sees_contact("c", 4);
    format!(
        "FROM (SELECT id, name, name_key, whatsapp, birth_date, \
     CASE WHEN this_year >= $2 THEN this_year ELSE next_year END AS birthday \
     FROM (SELECT *, \
           (birth_date + make_interval(years => (extract(year FROM $2) - extract(year FROM birth_date))::int))::date AS this_year, \
           (birth_date + make_interval(years => (extract(year FROM $2) - extract(year FROM birth_date))::int + 1))::date AS next_year \
           FROM customers.contacts c WHERE c.workspace_id = $1 AND c.deleted_at IS NULL \
           AND c.contact_type = 'person' AND c.birth_date IS NOT NULL AND {sees}) y) b \
     WHERE birthday <= $3 AND birthday > birth_date"
    )
}

pub(super) fn phone_digits(text: &str) -> Option<String> {
    let phone = text
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '.' | '(' | ')'));
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    (phone && !digits.is_empty()).then_some(digits)
}

async fn labels_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<LabelTag>>, UseCaseError> {
    let rows: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT cl.contact_id, l.id, l.name, l.color FROM customers.contact_labels cl \
         JOIN customers.labels l ON l.workspace_id = cl.workspace_id AND l.id = cl.label_id \
         WHERE cl.workspace_id = $1 AND cl.contact_id = ANY ($2) AND l.deleted_at IS NULL \
         ORDER BY l.name_key, l.id",
    )
    .bind(workspace_id)
    .bind(contact_ids)
    .fetch_all(conn)
    .await?;
    let mut labels: HashMap<Uuid, Vec<LabelTag>> = HashMap::new();
    for (contact_id, id, name, color) in rows {
        labels
            .entry(contact_id)
            .or_default()
            .push(LabelTag { id, name, color });
    }
    Ok(labels)
}

#[async_trait]
impl ContactRepository for PostgresContactRepository {
    async fn register(
        &self,
        scope: Scope,
        contact: &Contact,
        origin: Option<Origin>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        contacts::insert(&mut tx, &self.encryption, contact, origin).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<ContactRecord>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let Some(contact) = contacts::find(&mut conn, &self.encryption, scope, id).await? else {
            return Ok(None);
        };
        let labels = labels_of(&mut conn, scope.workspace_id(), &[id])
            .await?
            .remove(&id)
            .unwrap_or_default();
        let origin = data_facts::origin_of(&mut conn, scope, id).await?;
        Ok(Some(ContactRecord {
            origin,
            contact,
            labels,
            anonymized_on: None,
        }))
    }

    async fn find_anonymized(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Option<ContactRecord>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let found = contacts::find_anonymized(&mut conn, &self.encryption, scope, id).await?;
        Ok(found.map(|(contact, anonymized_at)| ContactRecord {
            contact,
            labels: Vec::new(),
            origin: None,
            anonymized_on: Some(clock::business_date(anonymized_at)),
        }))
    }

    async fn update(
        &self,
        scope: Scope,
        before: &Contact,
        after: &Contact,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        contacts::update(&mut tx, &self.encryption, scope, before, after).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        scope: Scope,
        id: Uuid,
        detail: RefusalDetail,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let sees = sees_contact("contacts", 3);
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT 1 FROM customers.contacts \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL AND {sees} FOR UPDATE"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(scope.only_member())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("contact"))?;
        if contacts::is_brought_by_another(&mut tx, scope, id).await? {
            return Err(UseCaseError::Refused(
                "Este cliente foi trazido por outra pessoa. Só ela pode remover.".into(),
            ));
        }
        // One that waits for the 5 years is applied to a removed customer too.
        refuse_open_erasure(&mut tx, workspace_id, &[id], false).await?;
        let in_use: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM customers.deal_parties p \
                 JOIN customers.deals d ON d.workspace_id = p.workspace_id AND d.id = p.deal_id \
                 WHERE p.workspace_id = $1 AND p.contact_id = $2 AND d.deleted_at IS NULL) \
             OR EXISTS (SELECT 1 FROM customers.contact_documents \
                 WHERE workspace_id = $1 AND contact_id = $2 AND deleted_at IS NULL)",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if in_use {
            return Err(UseCaseError::Refused(CONTACT_IN_USE.into()));
        }
        // Before the ownership, whose answer would send a landlord to a refusal.
        let rentals = self.properties.list_rentals(&mut tx, workspace_id, id);
        let today = clock::business_date(clock::now());
        if let Some(refusal) = rentals.await?.iter().find_map(|one| one.refusal(today)) {
            return Err(UseCaseError::Refused(match detail {
                RefusalDetail::Whole => refusal,
                RefusalDetail::WithoutRentals => CONTACT_IS_HELD.into(),
                RefusalDetail::Neutral => CONTACT_IS_KEPT.into(),
            }));
        }
        let owns_any = self.properties.owns_any(&mut tx, workspace_id, id);
        if owns_any.await? {
            let message = match detail {
                RefusalDetail::Neutral => CONTACT_IS_KEPT,
                _ => CONTACT_OWNS_PROPERTIES,
            };
            return Err(UseCaseError::Refused(message.into()));
        }
        sqlx::query(
            "UPDATE customers.contacts SET deleted_at = now(), updated_at = now(), version = version + 1 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let audit =
            ownership_requests::cancel_open(&mut tx, scope, id, Cancelled::Any, audit).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list(
        &self,
        scope: Scope,
        filter: &ContactFilter,
        page: PageRequest,
    ) -> Result<(Vec<ContactSummary>, u64), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let (text, document, whatsapp) = match &filter.term {
            Some(ContactTerm::Text(text)) => (Some(text.as_str()), None, None),
            Some(ContactTerm::Identity { document, whatsapp }) => (
                None,
                document.as_ref().map(Document::number),
                whatsapp.as_ref().map(WhatsApp::as_e164),
            ),
            None => (None, None, None),
        };
        let by_identity = matches!(filter.term, Some(ContactTerm::Identity { .. }));
        let digits = text.and_then(phone_digits);
        let profile = filter.profile.map(ContactProfile::as_str);
        let source = filter.source.map(LeadSource::as_str);
        let filtered = filtered();
        let mut conn = self.pool.acquire().await?;

        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {filtered}")))
                .bind(workspace_id)
                .bind(text)
                .bind(&digits)
                .bind(by_identity)
                .bind(document)
                .bind(whatsapp)
                .bind(profile)
                .bind(filter.label_id)
                .bind(source)
                .bind(scope.only_member())
                .bind(filter.has_pending_arrival)
                .bind(filter.has_made_referral)
                .fetch_one(&mut *conn)
                .await?;
        let rows: Vec<SummaryRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT c.id, c.contact_type, c.name, c.whatsapp, c.email, c.profiles, c.first_contact_on \
             {filtered} ORDER BY c.name_key, c.id LIMIT $13 OFFSET $14"
        )))
        .bind(workspace_id)
        .bind(text)
        .bind(&digits)
        .bind(by_identity)
        .bind(document)
        .bind(whatsapp)
        .bind(profile)
        .bind(filter.label_id)
        .bind(source)
        .bind(scope.only_member())
        .bind(filter.has_pending_arrival)
.bind(filter.has_made_referral)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;

        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut labels = labels_of(&mut conn, workspace_id, &ids).await?;
        let contacts = rows
            .into_iter()
            .map(|row| {
                let labels = labels.remove(&row.id).unwrap_or_default();
                row.into_summary(labels)
            })
            .collect::<Result<_, _>>()?;
        Ok((contacts, total.unsigned_abs()))
    }

    async fn list_matches(
        &self,
        scope: Scope,
        name: &str,
        whatsapp: &WhatsApp,
        email: Option<&Email>,
    ) -> Result<Vec<ContactMatch>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let sees = sees_contact("contacts", 6);
        let rows: Vec<MatchRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT id, name, whatsapp, email, whatsapp = $2 AS same_whatsapp, \
             coalesce(lower(email) = lower($3), false) AS same_email, \
             name_key = (SELECT customers.search_key($4)) AS same_name \
             FROM customers.contacts WHERE workspace_id = $1 AND deleted_at IS NULL AND {sees} \
             AND (whatsapp = $2 OR lower(email) = lower($3) OR name_key = (SELECT customers.search_key($4))) \
             ORDER BY same_whatsapp DESC, same_email DESC, same_name DESC, name_key, id LIMIT $5"
        )))
        .bind(workspace_id)
        .bind(whatsapp.as_e164())
        .bind(email.map(Email::address))
        .bind(name)
        .bind(MATCH_LIMIT as i64)
        .bind(scope.only_member())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| ContactMatch {
                id: row.id,
                name: row.name,
                whatsapp: WhatsApp::restore(row.whatsapp),
                email: row.email.map(Email::restore),
                same_whatsapp: row.same_whatsapp,
                same_email: row.same_email,
                same_name: row.same_name,
            })
            .collect())
    }

    async fn list_birthdays(
        &self,
        scope: Scope,
        from: Date,
        to: Date,
        page: PageRequest,
    ) -> Result<(Vec<BirthdayContact>, u64), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let birthdays = birthdays();
        let mut conn = self.pool.acquire().await?;
        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {birthdays}")))
                .bind(workspace_id)
                .bind(from)
                .bind(to)
                .bind(scope.only_member())
                .fetch_one(&mut *conn)
                .await?;
        let rows: Vec<BirthdayRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT id, name, whatsapp, birth_date, birthday {birthdays} \
             ORDER BY birthday, name_key, id LIMIT $5 OFFSET $6"
        )))
        .bind(workspace_id)
        .bind(from)
        .bind(to)
        .bind(scope.only_member())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let contacts = rows
            .into_iter()
            .map(|row| BirthdayContact {
                id: row.id,
                name: row.name,
                whatsapp: WhatsApp::restore(row.whatsapp),
                birth_date: row.birth_date,
                on: row.birthday,
            })
            .collect();
        Ok((contacts, total.unsigned_abs()))
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        outbox::publish(&mut conn, &audit).await
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use shared_kernel::{AuditAction, DocumentType};
    use time::macros::date;

    use super::*;
    use crate::application::audit::contact_event;
    use crate::enterprise::entities::{ContactData, Lead, LeadData, Utm};
    use crate::enterprise::value_objects::LeadIntent;
    use crate::infra::database::leads;
    use crate::test_support::{actor, encryption, full_contact_data, insert_contact, insert_deal};

    const AMBIGUOUS: &str = "62999989970";

    async fn repository(pool: &PgPool) -> PostgresContactRepository {
        shared_kernel::migrate(pool).await.unwrap();
        PostgresContactRepository::new(
            pool.clone(),
            encryption(),
            crate::test_support::no_properties(),
        )
    }

    fn audit(contact: &Contact, action: AuditAction) -> OutboxEvent {
        contact_event(
            &actor(contact.workspace_id(), &[]),
            action,
            Some(contact),
            contact,
        )
        .unwrap()
    }

    fn named(name: &str, whatsapp: &str) -> ContactData {
        ContactData::named(
            name.into(),
            WhatsApp::parse(whatsapp).unwrap(),
            clock::now(),
        )
    }

    async fn insert(pool: &PgPool, workspace_id: Uuid, data: ContactData) -> Contact {
        let contact = Contact::new(workspace_id, data, clock::now()).unwrap();
        let mut conn = pool.acquire().await.unwrap();
        contacts::insert(&mut conn, &encryption(), &contact, None)
            .await
            .unwrap();
        contact
    }

    async fn insert_label(pool: &PgPool, workspace_id: Uuid, name: &str, on: &Contact) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO customers.labels (id, workspace_id, name, color, created_at, updated_at) \
             VALUES ($1, $2, $3, 'blue', now(), now())",
        )
        .bind(id)
        .bind(workspace_id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO customers.contact_labels VALUES ($1, $2, $3)")
            .bind(workspace_id)
            .bind(on.id())
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
        id
    }

    async fn insert_document(pool: &PgPool, contact: &Contact) {
        sqlx::query(
            "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, \
             storage_key, content_type, size_bytes, created_at, updated_at) \
             VALUES ($1, $2, $3, 'other', 'a.pdf', $1::text, 'application/pdf', 1, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(contact.workspace_id())
        .bind(contact.id())
        .execute(pool)
        .await
        .unwrap();
    }

    async fn names(
        repository: &PostgresContactRepository,
        workspace_id: Uuid,
        filter: ContactFilter,
    ) -> Vec<String> {
        let (found, total) = repository
            .list(
                Scope::everything_in(workspace_id),
                &filter,
                PageRequest::default(),
            )
            .await
            .unwrap();
        assert_eq!(total, found.len() as u64);
        found.into_iter().map(|contact| contact.name).collect()
    }

    fn text(value: &str) -> ContactFilter {
        ContactFilter {
            term: Some(ContactTerm::Text(value.into())),
            ..Default::default()
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_list_filters_by_text_profile_label_and_source_in_one_workspace(pool: PgPool) {
        let repository = repository(&pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let joao = insert(&pool, ana, named("João  Inventado", "62900000003")).await;
        let full = insert(&pool, ana, full_contact_data()).await;
        let foreign = insert(&pool, bia, full_contact_data()).await;
        let vip = insert_label(&pool, ana, "Vip", &joao).await;
        let foreign_label = insert_label(&pool, bia, "Vip", &foreign).await;
        let deal = insert_deal(&pool, &[&joao]).await;
        let lead = LeadData {
            contact_id: joao.id(),
            deal_id: deal.id(),
            intent: LeadIntent::Buy,
            source: Some(LeadSource::Site),
            campaign: None,
            utm: Utm::default(),
            property_of_interest: None,
            down_payment_cents: None,
            desired_installment_cents: None,
            message: None,
            received_at: clock::now(),
            external_reference: None,
        };
        let mut conn = pool.acquire().await.unwrap();
        leads::insert(&mut conn, &Lead::new(ana, lead).unwrap())
            .await
            .unwrap();

        let everyone = names(&repository, ana, ContactFilter::default()).await;
        assert_eq!(everyone, ["Ana Inventada", "João  Inventado"]);
        for (value, expected) in [
            ("JOAO INVENT", vec!["João  Inventado"]),
            ("(62) 90000-0003", vec!["João  Inventado"]),
            ("+55 62 90000-0001", vec!["Ana Inventada"]),
            ("ANA@example", vec!["Ana Inventada"]),
            ("%", vec![]),
            ("_", vec![]),
            ("52998224725", vec![]),
        ] {
            assert_eq!(
                names(&repository, ana, text(value)).await,
                expected,
                "{value}"
            );
        }
        let by = |profile, label_id, source| ContactFilter {
            term: None,
            profile,
            label_id,
            source,
            has_pending_arrival: false,
            has_made_referral: false,
        };
        for (filter, expected) in [
            (by(Some(ContactProfile::Investor), None, None), 1),
            (by(Some(ContactProfile::Seller), None, None), 0),
            (by(None, Some(vip), None), 1),
            (by(None, Some(foreign_label), None), 0),
            (by(None, None, Some(LeadSource::Site)), 1),
            (by(None, None, Some(LeadSource::Organic)), 1),
            (by(None, None, Some(LeadSource::Ad)), 0),
        ] {
            assert_eq!(names(&repository, ana, filter).await.len(), expected);
        }

        let record = repository
            .find(Scope::everything_in(ana), joao.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(record.labels[0].name, "Vip");
        assert!(
            repository
                .find(Scope::everything_in(bia), joao.id())
                .await
                .unwrap()
                .is_none()
        );
        sqlx::query("UPDATE customers.labels SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        let record = repository
            .find(Scope::everything_in(ana), joao.id())
            .await
            .unwrap()
            .unwrap();
        assert!(record.labels.is_empty());
        assert!(
            names(&repository, ana, by(None, Some(vip), None))
                .await
                .is_empty()
        );

        let second = PageRequest::new(Some(2), Some(1)).unwrap();
        let (page, total) = repository
            .list(Scope::everything_in(ana), &ContactFilter::default(), second)
            .await
            .unwrap();
        assert_eq!((page.len(), total), (1, 2));
        assert_eq!(page[0].id, joao.id());
        repository
            .remove(
                Scope::everything_in(ana),
                full.id(),
                RefusalDetail::Whole,
                audit(&full, AuditAction::Deleted),
            )
            .await
            .unwrap();
        assert!(names(&repository, ana, text("ana")).await.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_identity_is_found_by_document_or_whatsapp_only_in_its_workspace(pool: PgPool) {
        let repository = repository(&pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let document = || Document::parse(DocumentType::Cpf, AMBIGUOUS).unwrap();
        for workspace_id in [ana, bia] {
            let by_document = ContactData {
                document: Some(document()),
                ..named("Do Documento", "62900000001")
            };
            insert(&pool, workspace_id, by_document).await;
        }
        insert(&pool, ana, named("Do WhatsApp", AMBIGUOUS)).await;
        let whatsapp = || WhatsApp::parse(AMBIGUOUS).unwrap();
        let identity = |document, whatsapp| ContactFilter {
            term: Some(ContactTerm::Identity { document, whatsapp }),
            ..Default::default()
        };

        for (workspace_id, document, whatsapp, expected) in [
            (
                ana,
                Some(document()),
                Some(whatsapp()),
                vec!["Do Documento", "Do WhatsApp"],
            ),
            (ana, None, Some(whatsapp()), vec!["Do WhatsApp"]),
            (ana, Some(document()), None, vec!["Do Documento"]),
            (ana, None, None, vec![]),
            (bia, None, Some(whatsapp()), vec![]),
        ] {
            let found = names(&repository, workspace_id, identity(document, whatsapp)).await;
            assert_eq!(found, expected);
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn matches_say_why_and_stop_at_five_strongest_first(pool: PgPool) {
        let repository = repository(&pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let email = Email::parse("casal@example.com").unwrap();
        for index in 0..4 {
            insert(
                &pool,
                ana,
                named("josé inventado", &format!("6290000001{index}")),
            )
            .await;
        }
        let by_email = ContactData {
            email: Some(Email::parse("Casal@Example.com").unwrap()),
            ..named("Por E-mail", "62900000020")
        };
        insert(&pool, ana, by_email).await;
        insert(&pool, ana, named("Por WhatsApp", "62900000030")).await;
        insert(&pool, bia, named("José Inventado", "62900000030")).await;
        let removed = insert(&pool, ana, named("José Inventado", "62900000030")).await;
        repository
            .remove(
                Scope::everything_in(ana),
                removed.id(),
                RefusalDetail::Whole,
                audit(&removed, AuditAction::Deleted),
            )
            .await
            .unwrap();
        let whatsapp = WhatsApp::parse("62900000030").unwrap();

        let found = repository
            .list_matches(
                Scope::everything_in(ana),
                "JOSE  INVENTADO",
                &whatsapp,
                Some(&email),
            )
            .await
            .unwrap();

        let reasons: Vec<_> = found
            .iter()
            .map(|found| (found.same_whatsapp, found.same_email, found.same_name))
            .collect();
        let name = (false, false, true);
        assert_eq!(
            reasons,
            [(true, false, false), (false, true, false), name, name, name]
        );
        let nobody = repository
            .list_matches(
                Scope::everything_in(ana),
                "Outra",
                &WhatsApp::parse("62900000099").unwrap(),
                None,
            )
            .await
            .unwrap();
        assert!(nobody.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_contact_in_a_deal_or_with_a_file_stays_with_one_message_for_both(pool: PgPool) {
        let repository = repository(&pool).await;
        let ana = Uuid::now_v7();
        let in_deal = insert_contact(&pool, ana, "Em Negócio").await;
        let with_file = insert_contact(&pool, ana, "Com Arquivo").await;
        insert_deal(&pool, &[&in_deal]).await;
        insert_document(&pool, &with_file).await;
        let remove = async |workspace_id: Uuid, contact: &Contact| {
            let audit = audit(contact, AuditAction::Deleted);
            repository
                .remove(
                    Scope::everything_in(workspace_id),
                    contact.id(),
                    RefusalDetail::Whole,
                    audit,
                )
                .await
                .map_err(|error| (error.status().as_u16(), error.body().error.message))
        };

        let refused = Err((409, CONTACT_IN_USE.to_string()));
        assert_eq!(remove(ana, &in_deal).await, refused);
        assert_eq!(remove(ana, &with_file).await, refused);
        let foreign = remove(Uuid::now_v7(), &in_deal).await;
        assert_eq!(foreign.unwrap_err().0, 404);
        let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(events, 0);

        for table in ["deals", "contact_documents"] {
            let sql = format!("UPDATE customers.{table} SET deleted_at = now()");
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap();
        }
        assert_eq!(remove(ana, &in_deal).await, Ok(()));
        assert_eq!(remove(ana, &with_file).await, Ok(()));
        assert_eq!(remove(ana, &in_deal).await.unwrap_err().0, 404);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_removal_waits_for_a_file_being_attached_and_then_refuses(pool: PgPool) {
        let repository = repository(&pool).await;
        let ana = Uuid::now_v7();
        let contact = insert_contact(&pool, ana, "Ana Inventada").await;
        let mut attaching = pool.begin().await.unwrap();
        contacts::hold(&mut attaching, Scope::everything_in(ana), &[contact.id()])
            .await
            .unwrap();

        let event = audit(&contact, AuditAction::Deleted);
        let id = contact.id();
        let removal = tokio::spawn(async move {
            repository
                .remove(Scope::everything_in(ana), id, RefusalDetail::Whole, event)
                .await
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!removal.is_finished());
        insert_document(&pool, &contact).await;
        attaching.commit().await.unwrap();

        assert!(matches!(
            removal.await.unwrap(),
            Err(UseCaseError::Refused(_))
        ));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn simultaneous_saves_keep_one_and_a_taken_document_is_refused(pool: PgPool) {
        let ana = Uuid::now_v7();
        let before = insert_contact(&pool, ana, "Ana Inventada").await;
        let saves: Vec<_> = (0..5)
            .map(|index| {
                let before = before.clone();
                let pool = pool.clone();
                tokio::spawn(async move {
                    let repository = repository(&pool).await;
                    let data = named(&format!("Versão {index}"), "62900000001");
                    let after = before.updated(data, clock::now()).unwrap();
                    let audit = audit(&after, AuditAction::Updated);
                    repository
                        .update(
                            Scope::everything_in(before.workspace_id()),
                            &before,
                            &after,
                            audit,
                        )
                        .await
                })
            })
            .collect();
        let mut saved = 0;
        for save in saves {
            match save.await.unwrap() {
                Ok(()) => saved += 1,
                Err(error) => assert!(matches!(error, UseCaseError::Conflict(_))),
            }
        }
        assert_eq!(saved, 1);
        let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(events, 1);

        let repository = repository(&pool).await;
        insert(&pool, ana, full_contact_data()).await;
        let current = repository
            .find(Scope::everything_in(ana), before.id())
            .await
            .unwrap()
            .unwrap();
        let taken = current
            .contact
            .updated(full_contact_data(), clock::now())
            .unwrap();
        let refused = repository
            .update(
                Scope::everything_in(current.contact.workspace_id()),
                &current.contact,
                &taken,
                audit(&taken, AuditAction::Updated),
            )
            .await;
        let error = refused.unwrap_err().body().error;
        assert_eq!(error.field.as_deref(), Some("document"));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn birthdays_cross_the_year_and_february_29_falls_on_the_28th(pool: PgPool) {
        let repository = repository(&pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let born = |name: &str, birth_date| ContactData {
            birth_date: Some(birth_date),
            ..named(name, "62900000001")
        };
        for (name, birth_date) in [
            ("Ontem", date!(1990 - 12 - 21)),
            ("Hoje", date!(1990 - 12 - 22)),
            ("Janeiro", date!(1985 - 01 - 21)),
            ("Depois", date!(1985 - 01 - 22)),
            ("Bissexto", date!(2000 - 02 - 29)),
        ] {
            insert(&pool, ana, born(name, birth_date)).await;
        }
        let company = ContactData {
            contact_type: ContactType::Company,
            ..born("Empresa", date!(1990 - 12 - 22))
        };
        insert(&pool, ana, company).await;
        insert(&pool, bia, born("De Fora", date!(1990 - 12 - 22))).await;
        let list = async |from: Date, to: Date| -> Vec<(String, Date)> {
            let (found, total) = repository
                .list_birthdays(Scope::everything_in(ana), from, to, PageRequest::default())
                .await
                .unwrap();
            assert_eq!(total, found.len() as u64);
            found
                .into_iter()
                .map(|contact| (contact.name, contact.on))
                .collect()
        };

        assert_eq!(
            list(date!(2026 - 12 - 22), date!(2027 - 01 - 21)).await,
            [
                ("Hoje".to_string(), date!(2026 - 12 - 22)),
                ("Janeiro".to_string(), date!(2027 - 01 - 21)),
            ]
        );
        for (from, on) in [
            (date!(2027 - 02 - 20), date!(2027 - 02 - 28)),
            (date!(2028 - 02 - 20), date!(2028 - 02 - 29)),
        ] {
            let found = list(from, from + time::Duration::days(30)).await;
            assert_eq!(found, [("Bissexto".to_string(), on)]);
        }
        let born_today = list(date!(2000 - 02 - 29), date!(2000 - 03 - 30)).await;
        assert!(born_today.is_empty());
    }
}
