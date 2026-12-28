use async_trait::async_trait;
use shared_kernel::{Document, DocumentType, PageRequest, UseCaseError};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::postgres_notice_repository::insert_notice;
use super::postgres_person_event_repository::insert_person_event;
use super::{PostgresPersonEventRepository, postgres_two_factor_repository, workspace_kind};
use crate::application::repositories::traits::{
    DataCopy, OwnDataRepository, PersonEventRepository,
};
use crate::enterprise::entities::{
    ContactChange, LeftAccount, MarketingConsent, Notice, NoticeKind, OwnAccount, OwnContactChange,
    OwnCreciCheck, OwnCreciCheckEvent, OwnData, OwnRegistration, OwnRuleAcceptance, OwnSession,
    PREVIOUS_EMAIL_LIFETIME, Session, TermsAcceptance, User,
};
use crate::enterprise::value_objects::{
    ContactChannel, CreciCheckDecision, CreciCheckEventKind, CreciCheckReason, CreciCheckSource,
    CreciType, Device, Role, WorkspaceKind,
};

pub struct PostgresOwnDataRepository {
    pool: PgPool,
}

impl PostgresOwnDataRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn registration(&self, user_id: Uuid) -> Result<Option<OwnRegistration>, UseCaseError> {
        let row = sqlx::query_as::<_, RegistrationRow>(
            "SELECT name, email, email_verified_at, phone, phone_verified_at, created_at, \
             marketing_consent_version, marketing_consented_at, marketing_revoked_at \
             FROM auth.users WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Into::into))
    }

    async fn accounts(&self, user_id: Uuid) -> Result<Vec<OwnAccount>, UseCaseError> {
        sqlx::query_as::<_, AccountRow>(
            "SELECT w.name, w.kind, m.role, m.finance_granted, m.created_at, \
             w.holder_document_type, w.holder_document \
             FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
             WHERE m.user_id = $1 AND m.deleted_at IS NULL AND w.deleted_at IS NULL \
             ORDER BY m.created_at, m.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn left_accounts(&self, user_id: Uuid) -> Result<Vec<LeftAccount>, UseCaseError> {
        let rows: Vec<(String, OffsetDateTime, OffsetDateTime)> = sqlx::query_as(
            "SELECT w.name, m.created_at, coalesce(m.deleted_at, w.deleted_at) \
             FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
             WHERE m.user_id = $1 AND (m.deleted_at IS NOT NULL OR w.deleted_at IS NOT NULL) \
             ORDER BY m.created_at, m.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        let left = |(name, joined_at, left_at)| LeftAccount {
            name,
            joined_at,
            left_at,
        };
        Ok(rows.into_iter().map(left).collect())
    }

    async fn terms_acceptances(&self, user_id: Uuid) -> Result<Vec<TermsAcceptance>, UseCaseError> {
        let rows: Vec<(String, OffsetDateTime)> = sqlx::query_as(
            "SELECT version, accepted_at FROM auth.terms_acceptances WHERE user_id = $1 \
             ORDER BY accepted_at, version",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        let accepted = |(version, accepted_at)| TermsAcceptance {
            version,
            accepted_at,
        };
        Ok(rows.into_iter().map(accepted).collect())
    }

    async fn rule_acceptances(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<OwnRuleAcceptance>, UseCaseError> {
        let rows: Vec<(String, i16, i16, OffsetDateTime)> = sqlx::query_as(
            "SELECT a.workspace_name, a.text_version, a.hold_days, a.accepted_at \
             FROM auth.rule_acceptances a JOIN auth.members m ON m.id = a.member_id \
             JOIN auth.workspaces w ON w.id = m.workspace_id \
             WHERE m.user_id = $1 AND m.deleted_at IS NULL AND w.deleted_at IS NULL \
             ORDER BY a.accepted_at, a.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        let accepted = |(agency_name, text_version, hold_days, accepted_at)| OwnRuleAcceptance {
            agency_name,
            text_version,
            hold_days,
            accepted_at,
        };
        Ok(rows.into_iter().map(accepted).collect())
    }

    async fn contact_changes(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<OwnContactChange>, UseCaseError> {
        let rows: Vec<(String, String, OffsetDateTime)> = sqlx::query_as(
            "SELECT channel, address, created_at FROM auth.contact_changes \
             WHERE user_id = $1 AND created_at > $2 ORDER BY created_at, channel",
        )
        .bind(user_id)
        .bind(now - ContactChange::LIFETIME)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(channel, address, created_at)| {
                Ok(OwnContactChange {
                    channel: ContactChannel::parse(&channel)?,
                    address,
                    created_at,
                })
            })
            .collect()
    }

    async fn sessions(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<OwnSession>, UseCaseError> {
        let rows: Vec<(
            Uuid,
            Option<String>,
            bool,
            OffsetDateTime,
            OffsetDateTime,
            bool,
        )> = sqlx::query_as(
            "SELECT id, device, mobile, last_used_at, created_at, \
                 EXISTS (SELECT 1 FROM auth.push_devices d WHERE d.session_id = sessions.id) \
                 FROM auth.sessions \
                 WHERE user_id = $1 AND ended_at IS NULL AND last_used_at > $2 AND created_at > $3 \
                 ORDER BY last_used_at DESC, id",
        )
        .bind(user_id)
        .bind(Session::idle_cutoff(now))
        .bind(Session::start_cutoff(now))
        .fetch_all(&self.pool)
        .await?;
        let session = |(id, name, mobile, last_used_at, started_at, gets_reminders)| OwnSession {
            session: Session::restore(id, user_id, Device { name, mobile }, last_used_at),
            started_at,
            gets_reminders,
        };
        Ok(rows.into_iter().map(session).collect())
    }

    async fn morning_email(&self, user_id: Uuid) -> Result<Option<bool>, UseCaseError> {
        Ok(
            sqlx::query_scalar("SELECT is_on FROM auth.morning_emails WHERE user_id = $1")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    async fn creci_check(&self, user_id: Uuid) -> Result<Option<OwnCreciCheck>, UseCaseError> {
        let row = sqlx::query_as::<_, CreciCheckRow>(
            "SELECT full_name, professional_name, document_type, document, creci_number, creci_state, creci_type, \
             asked_at, decision, reason, message, source, decided_at, check_again_on, barred_at \
             FROM auth.creci_checks WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let events = sqlx::query_as::<_, CreciCheckEventRow>(
            "SELECT event, creci_number, creci_state, reason, message, source, occurred_at \
             FROM auth.creci_check_events WHERE user_id = $1 AND event <> 'card_shown' \
             ORDER BY occurred_at DESC, id DESC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<Vec<OwnCreciCheckEvent>, UseCaseError>>()?;
        Ok(Some(row.into_check(events)?))
    }
}

fn creci_reason(stored: Option<String>) -> Result<Option<CreciCheckReason>, UseCaseError> {
    stored
        .map(|reason| CreciCheckReason::parse("reason", &reason))
        .transpose()
}

fn creci_source(stored: Option<String>) -> Result<Option<CreciCheckSource>, UseCaseError> {
    stored
        .map(|source| CreciCheckSource::parse("source", &source))
        .transpose()
}

#[derive(sqlx::FromRow)]
struct CreciCheckRow {
    full_name: String,
    professional_name: String,
    document_type: String,
    document: String,
    creci_number: String,
    creci_state: String,
    creci_type: String,
    asked_at: Option<OffsetDateTime>,
    decision: Option<String>,
    reason: Option<String>,
    message: Option<String>,
    source: Option<String>,
    decided_at: Option<OffsetDateTime>,
    check_again_on: Option<Date>,
    barred_at: Option<OffsetDateTime>,
}

impl CreciCheckRow {
    fn into_check(self, events: Vec<OwnCreciCheckEvent>) -> Result<OwnCreciCheck, UseCaseError> {
        let document_type = DocumentType::parse(&self.document_type)
            .ok_or_else(|| UseCaseError::Internal("unknown document type".into()))?;
        Ok(OwnCreciCheck {
            full_name: self.full_name,
            professional_name: self.professional_name,
            document: Document::restore(document_type, self.document),
            creci_number: self.creci_number,
            creci_state: self.creci_state,
            creci_type: CreciType::parse("type", &self.creci_type)?,
            asked_at: self.asked_at,
            decision: self
                .decision
                .map(|decision| CreciCheckDecision::parse("decision", &decision))
                .transpose()?,
            reason: creci_reason(self.reason)?,
            message: self.message,
            source: creci_source(self.source)?,
            decided_at: self.decided_at,
            check_again_on: self.check_again_on,
            barred_at: self.barred_at,
            events,
        })
    }
}

#[derive(sqlx::FromRow)]
struct CreciCheckEventRow {
    event: String,
    creci_number: String,
    creci_state: String,
    reason: Option<String>,
    message: Option<String>,
    source: Option<String>,
    occurred_at: OffsetDateTime,
}

impl TryFrom<CreciCheckEventRow> for OwnCreciCheckEvent {
    type Error = UseCaseError;

    fn try_from(row: CreciCheckEventRow) -> Result<Self, Self::Error> {
        Ok(Self {
            kind: CreciCheckEventKind::parse("event", &row.event)?,
            creci_number: row.creci_number,
            creci_state: row.creci_state,
            reason: creci_reason(row.reason)?,
            message: row.message,
            source: creci_source(row.source)?,
            occurred_at: row.occurred_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct RegistrationRow {
    name: String,
    email: String,
    email_verified_at: Option<OffsetDateTime>,
    phone: String,
    phone_verified_at: Option<OffsetDateTime>,
    created_at: OffsetDateTime,
    marketing_consent_version: Option<String>,
    marketing_consented_at: Option<OffsetDateTime>,
    marketing_revoked_at: Option<OffsetDateTime>,
}

impl From<RegistrationRow> for OwnRegistration {
    fn from(row: RegistrationRow) -> Self {
        Self {
            name: row.name,
            email: row.email,
            email_verified_at: row.email_verified_at,
            phone: row.phone,
            phone_verified_at: row.phone_verified_at,
            created_at: row.created_at,
            marketing_consent: row
                .marketing_consent_version
                .zip(row.marketing_consented_at)
                .map(|(version, granted_at)| MarketingConsent {
                    version,
                    granted_at,
                }),
            marketing_revoked_at: row.marketing_revoked_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct AccountRow {
    name: String,
    kind: String,
    role: String,
    finance_granted: bool,
    created_at: OffsetDateTime,
    holder_document_type: String,
    holder_document: String,
}

impl TryFrom<AccountRow> for OwnAccount {
    type Error = UseCaseError;

    fn try_from(row: AccountRow) -> Result<Self, Self::Error> {
        let kind = workspace_kind(&row.kind)?;
        let role = Role::parse(&row.role)?;
        let is_own = kind == WorkspaceKind::Individual && role == Role::Owner;
        let holder_document = is_own
            .then(|| {
                DocumentType::parse(&row.holder_document_type)
                    .ok_or_else(|| UseCaseError::Internal("unknown document type".into()))
            })
            .transpose()?
            .map(|document_type| Document::restore(document_type, row.holder_document));
        Ok(Self {
            name: row.name,
            kind,
            role,
            finance_granted: row.finance_granted,
            joined_at: row.created_at,
            holder_document,
        })
    }
}

#[async_trait]
impl OwnDataRepository for PostgresOwnDataRepository {
    async fn last_change_that_holds(
        &self,
        user_id: Uuid,
    ) -> Result<Option<OffsetDateTime>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT max(e.occurred_at) FROM auth.person_events e WHERE e.user_id = $1 \
             AND e.event IN ('password_recovered', 'email_changed', 'phone_changed') \
             AND NOT EXISTS (SELECT 1 FROM auth.two_factors t \
                 WHERE t.user_id = e.user_id AND t.enabled_at < e.occurred_at)",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn read(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<OwnData>, UseCaseError> {
        let Some(registration) = self.registration(user_id).await? else {
            return Ok(None);
        };
        let everything = PageRequest {
            page: 1,
            per_page: u32::MAX,
        };
        let (events, _) = PostgresPersonEventRepository::new(self.pool.clone())
            .list(user_id, everything)
            .await?;
        Ok(Some(OwnData {
            registration,
            accounts: self.accounts(user_id).await?,
            left_accounts: self.left_accounts(user_id).await?,
            terms_acceptances: self.terms_acceptances(user_id).await?,
            rule_acceptances: self.rule_acceptances(user_id).await?,
            contact_changes: self.contact_changes(user_id, now).await?,
            sessions: self.sessions(user_id, now).await?,
            events,
            dashboards: Vec::new(),
            creci_check: self.creci_check(user_id).await?,
            morning_email: self.morning_email(user_id).await?,
            of_other_modules: Vec::new(),
        }))
    }

    async fn record(&self, copy: DataCopy<'_>) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let is_the_same = sqlx::query(
            "SELECT 1 FROM auth.users \
             WHERE id = $1 AND password_hash = $2 AND deleted_at IS NULL FOR UPDATE",
        )
        .bind(copy.user.id())
        .bind(copy.user.password_hash())
        .fetch_optional(&mut *tx)
        .await?;
        if is_the_same.is_none() {
            return Ok(false);
        }
        if let Some((id, factor)) = copy.second_factor {
            let left =
                postgres_two_factor_repository::consume(&mut tx, id, factor, copy.at).await?;
            if left.is_none() {
                return Ok(false);
            }
        }
        for event in &copy.events {
            insert_person_event(&mut tx, event).await?;
        }
        tell_person(&mut tx, copy.user, NoticeKind::DataDownloaded, copy.at).await?;
        tx.commit().await?;
        Ok(true)
    }
}

/// At the address of now and at the ones changed a little before: who took the login may have changed it. The row of
/// the person is already locked.
pub(super) async fn tell_person(
    conn: &mut PgConnection,
    user: &User,
    kind: NoticeKind,
    at: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let current: String = sqlx::query_scalar("SELECT email FROM auth.users WHERE id = $1")
        .bind(user.id())
        .fetch_one(&mut *conn)
        .await?;
    let previous: Vec<String> = sqlx::query_scalar(
        "SELECT email FROM auth.previous_emails \
         WHERE user_id = $1 AND replaced_at > $2 AND lower(email) <> lower($3) ORDER BY email",
    )
    .bind(user.id())
    .bind(at - PREVIOUS_EMAIL_LIFETIME)
    .bind(&current)
    .fetch_all(&mut *conn)
    .await?;
    for recipient in std::iter::once(current).chain(previous) {
        let notice = Notice {
            recipient,
            ..Notice::new(user, kind, at)
        };
        insert_notice(conn, &notice).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::UserRepository;
    use crate::enterprise::entities::{PersonEvent, PersonEventKind};
    use crate::infra::database::PostgresUserRepository;
    use crate::test_support::insert_user;

    #[sqlx::test(migrations = "./migrations")]
    async fn a_password_changed_after_the_check_records_nothing(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let users = PostgresUserRepository::new(pool.clone());
        let user = users.find_by_id(ana).await.unwrap().unwrap();
        let now = shared_kernel::clock::now();
        let repository = PostgresOwnDataRepository::new(pool.clone());
        let copy = || DataCopy {
            user: &user,
            second_factor: None,
            events: vec![PersonEvent::new(
                PersonEventKind::DataDownloaded,
                ana,
                None,
                now,
            )],
            at: now,
        };
        let recorded = async || -> (i64, i64) {
            sqlx::query_as(
                "SELECT (SELECT count(*) FROM auth.person_events), (SELECT count(*) FROM auth.notices)",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        sqlx::query("UPDATE auth.users SET password_hash = 'another'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(!repository.record(copy()).await.unwrap());
        assert_eq!(recorded().await, (0, 0));

        sqlx::query("UPDATE auth.users SET password_hash = $1")
            .bind(user.password_hash())
            .execute(&pool)
            .await
            .unwrap();
        assert!(repository.record(copy()).await.unwrap());
        assert_eq!(recorded().await, (1, 1));
    }

    struct Decided {
        table: &'static str,
        goes: &'static str,
        /// Never in the file: a secret, only for the system, or of somebody else.
        stays: &'static str,
    }

    const DECIDED: [Decided; 30] = [
        // Written by whoever answers the request to leave, for a person who no longer signs in.
        Decided {
            table: "account_closures",
            goes: "",
            stays: "asked_at erase_from erased_at form_ids id member_ids user_id withdrawn_at workspace_id",
        },
        // Of the account and not of the person: the audit of the account has each request.
        Decided {
            table: "account_exports",
            goes: "",
            stays: "asked_at attempts expires_at id left_out started_at status user_id workspace_id",
        },
        Decided {
            table: "broker_profiles",
            goes: "agency bank_account bank_account_type bank_branch bank_name cities city complement creci_card_key creci_number creci_state creci_status creci_type district document document_type experience full_name languages neighborhoods phones photo_key pix_key pix_key_type position presentation professional_name social_links specialties state street street_number website zip_code",
            stays: "bank_details_version contact_version created_at creci_card_workspace_id creci_version identification_version photo_workspace_id presentation_version service_area_version updated_at user_id",
        },
        Decided {
            table: "contact_changes",
            goes: "address channel created_at",
            stays: "address_normalized session_id user_id",
        },
        // The work of our team, and not a datum of the person: what it looked at of the card is in the next one.
        Decided {
            table: "creci_case_views",
            goes: "",
            stays: "id occurred_at session_id team_user_id user_id what",
        },
        Decided {
            table: "creci_check_events",
            goes: "creci_number creci_state event message occurred_at reason source",
            stays: "consent_version id session_id team_user_id user_id",
        },
        Decided {
            table: "creci_checks",
            goes: "asked_at barred_at check_again_on creci_number creci_state creci_type decided_at decision document document_type full_name message professional_name reason source",
            stays: "card_key card_workspace_id created_at decided_by_user_id updated_at user_id version",
        },
        Decided {
            table: "invitations",
            goes: "",
            stays: "accepted_at created_at deleted_at email email_normalized expires_at id invited_by role token_hash updated_at workspace_id",
        },
        Decided {
            table: "members",
            goes: "created_at deleted_at finance_granted kind role",
            stays: "id updated_at user_id workspace_id",
        },
        Decided {
            table: "morning_emails",
            goes: "is_on",
            stays: "attempts day done_at email_id next_attempt_at user_id",
        },
        Decided {
            table: "notices",
            goes: "",
            stays: "attempts departure_id ended_by_member_id id kind left_member_id next_attempt_at occurred_at recipient user_id",
        },
        Decided {
            table: "password_recoveries",
            goes: "",
            stays: "created_at email_normalized expires_at token_hash user_id",
        },
        Decided {
            table: "person_events",
            goes: "channel event occurred_at",
            stays: "id session_id user_id",
        },
        // Of our own team, and never of a customer of ours.
        Decided {
            table: "platform_entries",
            goes: "",
            stays: "entered_at expires_at id session_id user_id",
        },
        Decided {
            table: "platform_members",
            goes: "",
            stays: "added_at id removed_at two_factor_id user_id",
        },
        Decided {
            table: "previous_emails",
            goes: "",
            stays: "email replaced_at user_id",
        },
        // The session says only whether it has one.
        Decided {
            table: "push_devices",
            goes: "",
            stays: "created_at endpoint_hash session_id subscription told",
        },
        Decided {
            table: "rate_limits",
            goes: "",
            stays: "hits scope subject_hash",
        },
        Decided {
            table: "recovery_codes",
            goes: "",
            stays: "code_hash created_at id two_factor_id used_at",
        },
        Decided {
            table: "recovery_links",
            goes: "",
            stays: "created_at email_normalized expires_at token_hash user_id",
        },
        Decided {
            table: "refresh_tokens",
            goes: "",
            stays: "created_at replaced_at session_id token_hash",
        },
        Decided {
            table: "rule_acceptances",
            goes: "accepted_at hold_days text_version workspace_name",
            stays: "id member_id workspace_id",
        },
        Decided {
            table: "sessions",
            goes: "created_at device last_used_at mobile",
            stays: "active_workspace_id ended_at id user_id",
        },
        Decided {
            table: "terms_acceptances",
            goes: "accepted_at version",
            stays: "user_id",
        },
        Decided {
            table: "terms_emails",
            goes: "",
            stays: "id next_attempt_at sent_at user_id version",
        },
        Decided {
            table: "terms_notices",
            goes: "",
            stays: "seen_at user_id version",
        },
        Decided {
            table: "two_factors",
            goes: "",
            stays: "created_at enabled_at encrypted_secret id last_used_step user_id",
        },
        Decided {
            table: "users",
            goes: "created_at email email_verified_at marketing_consent_version marketing_consented_at marketing_revoked_at name phone phone_verified_at",
            stays: "deleted_at email_normalized id password_hash terms_accepted_at terms_version updated_at",
        },
        Decided {
            table: "verification_codes",
            goes: "",
            stays: "attempts channel code_hash consumed_at created_at expires_at id resend_at resend_block updated_at user_id",
        },
        Decided {
            table: "workspaces",
            goes: "deleted_at holder_document holder_document_type kind name",
            stays: "access_epoch created_at hold_days id suspended_at updated_at",
        },
    ];

    #[sqlx::test(migrations = "./migrations")]
    async fn every_column_was_decided_for_the_copy_of_the_own_data(pool: PgPool) {
        let columns: Vec<(String, String)> = sqlx::query_as(
            "SELECT table_name::text, string_agg(column_name, ' ' ORDER BY column_name COLLATE \"C\") \
             FROM information_schema.columns \
             WHERE table_schema = 'auth' AND table_name <> '_sqlx_migrations' GROUP BY table_name \
             ORDER BY table_name COLLATE \"C\"",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let decided: Vec<(String, String)> = DECIDED
            .iter()
            .map(|decided| {
                let mut columns: Vec<_> = [decided.goes, decided.stays]
                    .into_iter()
                    .flat_map(str::split_whitespace)
                    .collect();
                columns.sort_unstable();
                (decided.table.to_string(), columns.join(" "))
            })
            .collect();

        assert_eq!(
            columns, decided,
            "a new table or column of auth: decide whether it goes in the file of \
             \"Baixar meus dados\" (docs/product/legal-and-own-account.md) and say so here"
        );
    }
}
