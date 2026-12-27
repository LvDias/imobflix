use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::membership;
use super::stored;
use crate::application::repositories::traits::{LeadFormRepository, ListedLeadForm};
use crate::application::scope::Scope;
use crate::enterprise::entities::{LeadForm, LeadFormData};
use crate::enterprise::value_objects::{LeadIntent, SiteAddress};

const SELECT: &str = "SELECT f.id, f.created_at, f.workspace_id, f.version, f.public_key, f.consent_version, f.name, \
     f.intent, f.sites, f.is_active, c.text AS consent_text, c.notice, c.policy_url, c.policy_name \
     FROM customers.lead_forms f \
     JOIN customers.lead_form_consents c ON c.workspace_id = f.workspace_id AND c.form_id = f.id \
     AND c.version = f.consent_version";

pub struct PostgresLeadFormRepository {
    pool: PgPool,
}

impl PostgresLeadFormRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn store_new(
        &self,
        scope: Scope,
        form: &LeadForm,
        is_broker_site: bool,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let data = form.data();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let inserted = sqlx::query(
            "INSERT INTO customers.lead_forms (id, workspace_id, version, public_key, consent_version, name, \
             intent, sites, is_active, is_broker_site, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, now(), now()) \
             ON CONFLICT (workspace_id) WHERE is_broker_site DO NOTHING",
        )
        .bind(form.id())
        .bind(form.workspace_id())
        .bind(form.version())
        .bind(form.key())
        .bind(form.consent_version())
        .bind(&data.name)
        .bind(data.intent.as_str())
        .bind(origins(form))
        .bind(data.is_active)
        .bind(is_broker_site)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("lead_form".into()));
        }
        insert_consent(&mut tx, form).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[derive(sqlx::FromRow)]
struct LeadFormRow {
    id: Uuid,
    workspace_id: Uuid,
    version: i64,
    public_key: Uuid,
    consent_version: i32,
    name: String,
    intent: String,
    sites: Vec<String>,
    is_active: bool,
    consent_text: String,
    notice: Option<String>,
    policy_url: Option<String>,
    policy_name: Option<String>,
    #[sqlx(default)]
    has_old_code: bool,
}

impl TryFrom<LeadFormRow> for LeadForm {
    type Error = UseCaseError;

    fn try_from(row: LeadFormRow) -> Result<Self, Self::Error> {
        let data = LeadFormData {
            name: row.name,
            intent: stored("lead_forms.intent", LeadIntent::parse(&row.intent))?,
            sites: row.sites.into_iter().map(SiteAddress::restore).collect(),
            consent_text: row.consent_text,
            notice: row.notice,
            policy_url: row.policy_url,
            policy_name: row.policy_name,
            is_active: row.is_active,
        };
        Ok(LeadForm::restore(
            row.id,
            row.workspace_id,
            row.version,
            row.public_key,
            row.consent_version,
            data,
        ))
    }
}

impl TryFrom<LeadFormRow> for ListedLeadForm {
    type Error = UseCaseError;

    fn try_from(row: LeadFormRow) -> Result<Self, Self::Error> {
        Ok(Self {
            has_old_code: row.has_old_code,
            form: row.try_into()?,
        })
    }
}

fn origins(form: &LeadForm) -> Vec<&str> {
    form.data().sites.iter().map(SiteAddress::origin).collect()
}

async fn insert_consent(conn: &mut PgConnection, form: &LeadForm) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.lead_form_consents (workspace_id, form_id, version, text, notice, policy_url, \
         policy_name, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, now())",
    )
    .bind(form.workspace_id())
    .bind(form.id())
    .bind(form.consent_version())
    .bind(&form.data().consent_text)
    .bind(&form.data().notice)
    .bind(&form.data().policy_url)
    .bind(&form.data().policy_name)
    .execute(conn)
    .await?;
    Ok(())
}

#[async_trait]
impl LeadFormRepository for PostgresLeadFormRepository {
    async fn find_by_id(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<LeadForm>, UseCaseError> {
        let sql =
            format!("{SELECT} WHERE f.workspace_id = $1 AND f.id = $2 AND NOT f.is_broker_site");
        sqlx::query_as::<_, LeadFormRow>(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn find_by_key(&self, key: Uuid) -> Result<Option<LeadForm>, UseCaseError> {
        let sql = format!("{SELECT} WHERE f.public_key = $1 AND NOT f.is_broker_site");
        sqlx::query_as::<_, LeadFormRow>(sqlx::AssertSqlSafe(sql))
            .bind(key)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn find_of_broker_site(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<LeadForm>, UseCaseError> {
        let sql = format!("{SELECT} WHERE f.workspace_id = $1 AND f.is_broker_site");
        sqlx::query_as::<_, LeadFormRow>(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<ListedLeadForm>, u64), UseCaseError> {
        let total: i64 =
            sqlx::query_scalar("SELECT count(*) FROM customers.lead_forms WHERE workspace_id = $1 AND NOT is_broker_site")
                .bind(workspace_id)
                .fetch_one(&self.pool)
                .await?;
        let sql = format!(
            "SELECT form.*, EXISTS (SELECT 1 FROM customers.lead_submissions s \
             WHERE s.form_id = form.id AND s.workspace_id = form.workspace_id \
             AND s.accepted_at > now() - interval '30 days' \
             AND s.consent_version IS DISTINCT FROM form.consent_version) AS has_old_code \
             FROM ({SELECT} WHERE f.workspace_id = $1 AND NOT f.is_broker_site \
             ORDER BY f.created_at DESC, f.id DESC LIMIT $2 OFFSET $3) AS form \
             ORDER BY form.created_at DESC, form.id DESC"
        );
        let forms = sqlx::query_as::<_, LeadFormRow>(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<_, _>>()?;
        Ok((forms, total.unsigned_abs()))
    }

    async fn insert(
        &self,
        scope: Scope,
        form: &LeadForm,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.store_new(scope, form, false, event).await
    }

    async fn insert_of_broker_site(
        &self,
        scope: Scope,
        form: &LeadForm,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.store_new(scope, form, true, event).await
    }

    async fn update(
        &self,
        scope: Scope,
        before: &LeadForm,
        after: &LeadForm,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let data = after.data();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let updated = sqlx::query(
            "UPDATE customers.lead_forms SET version = $4, public_key = $5, consent_version = $6, name = $7, \
             intent = $8, sites = $9, is_active = $10, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND version = $3",
        )
        .bind(before.workspace_id())
        .bind(before.id())
        .bind(before.version())
        .bind(after.version())
        .bind(after.key())
        .bind(after.consent_version())
        .bind(&data.name)
        .bind(data.intent.as_str())
        .bind(origins(after))
        .bind(data.is_active)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("lead_form".into()));
        }
        if before.consent_version() != after.consent_version() {
            insert_consent(&mut tx, after).await?;
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::AuditAction;

    use super::*;
    use crate::application::audit::lead_form_event;
    use crate::test_support::{actor, lead_form_data};

    #[sqlx::test(migrations = "./migrations")]
    async fn a_form_keeps_every_text_and_never_leaves_its_workspace(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let repository = PostgresLeadFormRepository::new(pool.clone());
        let owner = actor(ana, &[]);
        let form = LeadForm::new(ana, lead_form_data()).unwrap();
        let event = |form| lead_form_event(&owner, AuditAction::Created, None, form).unwrap();
        repository
            .insert(
                Scope::everything_in(form.workspace_id()),
                &form,
                &event(&form),
            )
            .await
            .unwrap();

        let reworded = LeadFormData {
            consent_text: "Outro texto".into(),
            policy_url: Some("https://exemplo.com.br/privacidade".into()),
            is_active: false,
            ..lead_form_data()
        };
        let after = form.updated(reworded, Some("Ana Imóveis".into())).unwrap();
        repository
            .update(
                Scope::everything_in(form.workspace_id()),
                &form,
                &after,
                &event(&form),
            )
            .await
            .unwrap();
        let stale = repository
            .update(
                Scope::everything_in(form.workspace_id()),
                &form,
                &after,
                &event(&form),
            )
            .await;
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));
        let rekeyed = after.with_new_key();
        repository
            .update(
                Scope::everything_in(after.workspace_id()),
                &after,
                &rekeyed,
                &event(&form),
            )
            .await
            .unwrap();

        assert_eq!(repository.find_by_key(form.key()).await.unwrap(), None);
        for found in [
            repository.find_by_key(rekeyed.key()).await.unwrap(),
            repository.find_by_id(ana, form.id()).await.unwrap(),
        ] {
            assert_eq!(found.as_ref(), Some(&rekeyed));
        }
        let page = PageRequest::default();
        let (own, total) = repository.list(ana, page).await.unwrap();
        assert_eq!((&own[0].form, total), (&rekeyed, 1));
        assert!(!own[0].has_old_code);
        type Shown = (String, Option<String>, Option<String>, Option<String>);
        let shown: Vec<Shown> = sqlx::query_as(
            "SELECT text, notice, policy_url, policy_name FROM customers.lead_form_consents ORDER BY version",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let new = after.data().clone();
        assert_eq!(
            shown,
            [
                ("Autorizo o contato.".into(), new.notice.clone(), None, None),
                (
                    new.consent_text,
                    new.notice,
                    new.policy_url,
                    Some("Ana Imóveis".into())
                )
            ]
        );

        assert_eq!(repository.find_by_id(bia, form.id()).await.unwrap(), None);
        assert_eq!(repository.list(bia, page).await.unwrap().1, 0);
        let foreign = LeadForm::restore(
            form.id(),
            bia,
            rekeyed.version(),
            rekeyed.key(),
            rekeyed.consent_version(),
            lead_form_data(),
        );
        let intruder = foreign.with_new_key();
        let refused = repository
            .update(
                Scope::everything_in(foreign.workspace_id()),
                &foreign,
                &intruder,
                &event(&form),
            )
            .await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    }
}
