//! The only SQL that writes `auth.creci_checks` and `auth.creci_check_events`, for who asks and for our team.

use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::postgres_profile_repository::{document, stored_file};
use crate::application::repositories::traits::creci_check_repository::LAST_EVENTS;
use crate::enterprise::entities::creci_check::{
    CheckedData, CreciCheck, CreciCheckEvent, CreciCheckState, Decision, Outcome, Reason,
    WaitingRequest,
};
use crate::enterprise::entities::{Creci, Identification, Profile, ProfileData, Registration};
use crate::enterprise::value_objects::{
    CreciCheckDecision, CreciCheckEventKind, CreciCheckReason, CreciCheckSource, CreciStatus,
    CreciType, ProfileFile, ProfileStep,
};

/// What `comparable_number` says, in the database: exactly this, or the index does not serve.
pub const COMPARABLE_NUMBER: &str =
    "ltrim(upper(regexp_replace(creci_number, '[^[:alnum:]]', '', 'g')), '0')";

/// The check of a person beside what their profile says at the same moment.
pub struct Compared {
    /// Only the steps Identificação and CRECI, and the photo of the card.
    pub profile: Profile,
    /// None for who never asked.
    pub check: Option<CreciCheck>,
}

impl Compared {
    pub fn state(&self) -> CreciCheckState {
        let said = CheckedData::of(&self.profile);
        let card = self.profile.file(ProfileFile::CreciCard);
        self.check
            .as_ref()
            .map_or(CreciCheckState::NotAsked, |check| {
                check.state(said.as_ref(), card)
            })
    }
}

/// Before anything else in a transaction that writes a check, but the login, which comes first: the profile and then
/// the check, so that nobody waits for somebody who waits for them.
pub async fn lock(conn: &mut PgConnection, user_id: Uuid) -> Result<Compared, UseCaseError> {
    compared(conn, user_id, "FOR UPDATE").await
}

pub async fn read(conn: &mut PgConnection, user_id: Uuid) -> Result<Compared, UseCaseError> {
    compared(conn, user_id, "").await
}

async fn compared(
    conn: &mut PgConnection,
    user_id: Uuid,
    lock: &'static str,
) -> Result<Compared, UseCaseError> {
    let profile = format!(
        "SELECT full_name, professional_name, document_type, document, identification_version, creci_number, creci_state, \
         creci_type, creci_status, creci_card_workspace_id, creci_card_key, creci_version \
         FROM auth.broker_profiles WHERE user_id = $1 {lock}"
    );
    let profile: Option<ProfileRow> = sqlx::query_as(sqlx::AssertSqlSafe(profile))
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    let check = format!(
        "SELECT user_id, full_name, professional_name, document_type, document, creci_number, creci_state, creci_type, \
         card_workspace_id, card_key, asked_at, decision, reason, message, source, decided_at, decided_by_user_id, \
         check_again_on, barred_at, version FROM auth.creci_checks WHERE user_id = $1 {lock}"
    );
    let check: Option<CheckRow> = sqlx::query_as(sqlx::AssertSqlSafe(check))
        .bind(user_id)
        .fetch_optional(conn)
        .await?;
    let data = profile.map(ProfileRow::into_data).transpose()?;
    // The name and the CPF of the sign-up are not said by the person, and nothing here looks at them.
    let registration = Registration {
        name: String::new(),
        holder_document: None,
    };
    Ok(Compared {
        profile: Profile::restore(registration, data.unwrap_or_default()),
        check: check.map(CheckRow::into_check).transpose()?,
    })
}

/// The row as a change of `CreciCheck` gave it back, and what happened. A row that is not one version ahead of
/// the stored one is a conflict.
pub async fn save(
    conn: &mut PgConnection,
    check: &CreciCheck,
    event: &CreciCheckEvent,
) -> Result<(), UseCaseError> {
    let data = &check.data;
    let waiting = check.waiting.as_ref();
    let decision = check.decision.as_ref();
    let outcome = decision.map(|decision| &decision.outcome);
    let check_again_on = match outcome {
        Some(Outcome::Approved { check_again_on, .. }) => Some(*check_again_on),
        _ => None,
    };
    let saved = sqlx::query(
        "INSERT INTO auth.creci_checks AS c (user_id, full_name, professional_name, document_type, document, creci_number, \
         creci_state, creci_type, card_workspace_id, card_key, asked_at, decision, reason, message, source, decided_at, \
         decided_by_user_id, check_again_on, barred_at, version, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $21) \
         ON CONFLICT (user_id) DO UPDATE SET full_name = excluded.full_name, professional_name = excluded.professional_name, \
         document_type = excluded.document_type, document = excluded.document, creci_number = excluded.creci_number, \
         creci_state = excluded.creci_state, creci_type = excluded.creci_type, \
         card_workspace_id = excluded.card_workspace_id, card_key = excluded.card_key, asked_at = excluded.asked_at, \
         decision = excluded.decision, reason = excluded.reason, message = excluded.message, source = excluded.source, \
         decided_at = excluded.decided_at, decided_by_user_id = excluded.decided_by_user_id, \
         check_again_on = excluded.check_again_on, barred_at = excluded.barred_at, version = excluded.version, \
         updated_at = excluded.updated_at WHERE c.version = excluded.version - 1",
    )
    .bind(check.user_id)
    .bind(&data.full_name)
    .bind(&data.professional_name)
    .bind(data.document.document_type().as_str())
    .bind(data.document.number())
    .bind(&data.creci_number)
    .bind(&data.creci_state)
    .bind(data.creci_type.as_str())
    .bind(waiting.map(|waiting| waiting.card.workspace_id))
    .bind(waiting.map(|waiting| &waiting.card.key))
    .bind(waiting.map(|waiting| waiting.asked_at))
    .bind(outcome.map(|outcome| outcome.decision().as_str()))
    .bind(outcome.and_then(Outcome::reason).map(|reason| reason.code().as_str()))
    .bind(outcome.and_then(Outcome::reason).and_then(Reason::message))
    .bind(outcome.and_then(Outcome::source).map(CreciCheckSource::as_str))
    .bind(decision.map(|decision| decision.decided_at))
    .bind(decision.map(|decision| decision.decided_by_user_id))
    .bind(check_again_on)
    .bind(check.barred_at)
    .bind(check.version)
    .bind(event.occurred_at)
    .execute(&mut *conn)
    .await?;
    if saved.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("creci_check".into()));
    }
    insert_event(conn, event).await
}

/// By itself only for the look at the card, which changes nothing in the check.
pub async fn insert_event(
    conn: &mut PgConnection,
    event: &CreciCheckEvent,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO auth.creci_check_events (id, user_id, team_user_id, event, creci_number, creci_state, reason, message, \
         source, consent_version, session_id, occurred_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(event.id)
    .bind(event.user_id)
    .bind(event.team_user_id)
    .bind(event.kind.as_str())
    .bind(&event.creci_number)
    .bind(&event.creci_state)
    .bind(event.reason.as_ref().map(|reason| reason.code().as_str()))
    .bind(event.reason.as_ref().and_then(Reason::message))
    .bind(event.source.map(CreciCheckSource::as_str))
    .bind(event.consent_version)
    .bind(event.session_id)
    .bind(event.occurred_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// The last ones, the newest first. Without `card_shown`, which is the same look as its `card_opened`.
pub async fn last_events(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<Vec<CreciCheckEvent>, UseCaseError> {
    let rows: Vec<EventRow> = sqlx::query_as(
        "SELECT id, user_id, team_user_id, event, creci_number, creci_state, reason, message, source, consent_version, \
         session_id, occurred_at \
         FROM auth.creci_check_events WHERE user_id = $1 AND event <> 'card_shown' \
         ORDER BY occurred_at DESC, id DESC LIMIT $2",
    )
    .bind(user_id)
    .bind(i64::from(LAST_EVENTS))
    .fetch_all(conn)
    .await?;
    rows.into_iter().map(EventRow::into_event).collect()
}

#[derive(sqlx::FromRow)]
struct ProfileRow {
    full_name: Option<String>,
    professional_name: Option<String>,
    document_type: Option<String>,
    document: Option<String>,
    identification_version: i32,
    creci_number: Option<String>,
    creci_state: Option<String>,
    creci_type: Option<String>,
    creci_status: Option<String>,
    creci_card_workspace_id: Option<Uuid>,
    creci_card_key: Option<String>,
    creci_version: i32,
}

impl ProfileRow {
    fn into_data(self) -> Result<ProfileData, UseCaseError> {
        let mut data = ProfileData {
            identification: Identification {
                full_name: self.full_name,
                professional_name: self.professional_name,
                document: document(self.document_type, self.document),
            },
            creci: Creci {
                number: self.creci_number,
                state: self.creci_state,
                creci_type: CreciType::parse_optional("type", self.creci_type)?,
                status: CreciStatus::parse_optional("status", self.creci_status)?,
                ..Creci::default()
            },
            creci_card: stored_file(self.creci_card_workspace_id, self.creci_card_key),
            ..ProfileData::default()
        };
        data.versions[ProfileStep::Identification as usize] = self.identification_version;
        data.versions[ProfileStep::Creci as usize] = self.creci_version;
        Ok(data)
    }
}

#[derive(sqlx::FromRow)]
struct CheckRow {
    user_id: Uuid,
    full_name: String,
    professional_name: String,
    document_type: String,
    document: String,
    creci_number: String,
    creci_state: String,
    creci_type: String,
    card_workspace_id: Option<Uuid>,
    card_key: Option<String>,
    asked_at: Option<OffsetDateTime>,
    decision: Option<String>,
    reason: Option<String>,
    message: Option<String>,
    source: Option<String>,
    decided_at: Option<OffsetDateTime>,
    decided_by_user_id: Option<Uuid>,
    check_again_on: Option<Date>,
    barred_at: Option<OffsetDateTime>,
    version: i64,
}

fn broken() -> UseCaseError {
    UseCaseError::Internal("a stored CRECI check is incomplete".into())
}

fn reason(code: Option<String>, message: Option<String>) -> Result<Option<Reason>, UseCaseError> {
    code.map(|code| {
        let code = CreciCheckReason::parse("reason", &code)?;
        Ok(Reason::restore(code, message))
    })
    .transpose()
}

fn source(code: Option<String>) -> Result<Option<CreciCheckSource>, UseCaseError> {
    code.map(|code| CreciCheckSource::parse("source", &code))
        .transpose()
}

impl CheckRow {
    fn into_check(self) -> Result<CreciCheck, UseCaseError> {
        let reason = reason(self.reason, self.message)?;
        let decision = self
            .decision
            .map(|decision| {
                let outcome = match CreciCheckDecision::parse("decision", &decision)? {
                    CreciCheckDecision::Approved => Outcome::Approved {
                        source: source(self.source)?.ok_or_else(broken)?,
                        check_again_on: self.check_again_on.ok_or_else(broken)?,
                    },
                    CreciCheckDecision::Refused => Outcome::Refused(reason.ok_or_else(broken)?),
                    CreciCheckDecision::Suspended => Outcome::Suspended(reason.ok_or_else(broken)?),
                };
                Ok::<_, UseCaseError>(Decision {
                    outcome,
                    decided_at: self.decided_at.ok_or_else(broken)?,
                    decided_by_user_id: self.decided_by_user_id.ok_or_else(broken)?,
                })
            })
            .transpose()?;
        let waiting = self
            .asked_at
            .map(|asked_at| {
                let card = stored_file(self.card_workspace_id, self.card_key);
                Ok::<_, UseCaseError>(WaitingRequest {
                    asked_at,
                    card: card.ok_or_else(broken)?,
                })
            })
            .transpose()?;
        Ok(CreciCheck {
            user_id: self.user_id,
            data: CheckedData {
                full_name: self.full_name,
                professional_name: self.professional_name,
                document: document(Some(self.document_type), Some(self.document))
                    .ok_or_else(broken)?,
                creci_number: self.creci_number,
                creci_state: self.creci_state,
                creci_type: CreciType::parse("type", &self.creci_type)?,
            },
            waiting,
            decision,
            barred_at: self.barred_at,
            version: self.version,
        })
    }
}

#[derive(sqlx::FromRow)]
struct EventRow {
    id: Uuid,
    user_id: Uuid,
    team_user_id: Option<Uuid>,
    event: String,
    creci_number: String,
    creci_state: String,
    reason: Option<String>,
    message: Option<String>,
    source: Option<String>,
    consent_version: Option<i32>,
    session_id: Uuid,
    occurred_at: OffsetDateTime,
}

impl EventRow {
    fn into_event(self) -> Result<CreciCheckEvent, UseCaseError> {
        Ok(CreciCheckEvent {
            id: self.id,
            user_id: self.user_id,
            team_user_id: self.team_user_id,
            kind: CreciCheckEventKind::parse("event", &self.event)?,
            creci_number: self.creci_number,
            creci_state: self.creci_state,
            reason: reason(self.reason, self.message)?,
            source: source(self.source)?,
            consent_version: self.consent_version,
            session_id: self.session_id,
            occurred_at: self.occurred_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use time::macros::datetime;

    use super::*;
    use crate::enterprise::entities::creci_check::{Evidence, comparable_number};
    use crate::test_support::{insert_user, insert_workspace, wait_for_a_blocked_query};

    const NOW: OffsetDateTime = datetime!(2026-12-26 17:05 UTC);

    async fn profile_of_ana(pool: &PgPool) -> Uuid {
        let ana = insert_user(pool, "ana@example.com", "62900000001").await;
        sqlx::query(
            "INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, \
             identification_version, creci_number, creci_state, creci_type, creci_status, creci_version, \
             creci_card_workspace_id, creci_card_key, created_at, updated_at) \
             VALUES ($1, 'Ana Exemplo', 'Ana', 'cpf', '52998224725', 1, '00000', 'GO', 'individual', 'active', 1, \
             $2, 'card', now(), now())",
        )
        .bind(ana)
        .bind(insert_workspace(pool, "52998224725").await)
        .execute(pool)
        .await
        .unwrap();
        ana
    }

    async fn save_alone(
        pool: &PgPool,
        check: &CreciCheck,
        event: &CreciCheckEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = pool.begin().await?;
        save(&mut tx, check, event).await?;
        tx.commit().await?;
        Ok(())
    }

    fn decided(check: &CreciCheck) -> CreciCheckEvent {
        let decision = check.decision.as_ref().unwrap();
        CreciCheckEvent::decided(check, decision, Uuid::from_u128(5))
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn each_state_comes_back_as_it_was_saved_with_its_event(pool: PgPool) {
        let ana = profile_of_ana(&pool).await;
        let team = Uuid::from_u128(9);
        let now = async || read(&mut pool.acquire().await.unwrap(), ana).await.unwrap();
        let before = now().await;
        assert!(before.check.is_none() && before.state() == CreciCheckState::NotAsked);

        let ask = |previous| CreciCheck::ask(previous, ana, &before.profile, NOW).unwrap();
        let waiting = ask(None);
        let event = CreciCheckEvent::asked(&waiting, Uuid::from_u128(5), NOW);
        save_alone(&pool, &waiting, &event).await.unwrap();
        assert!(now().await.check.as_ref() == Some(&waiting));
        assert!(now().await.state() == CreciCheckState::Waiting);

        let evidence = Evidence {
            version: 1,
            saw_same_number: false,
            same_number_now: false,
            card_opened_at: Some(NOW),
        };
        let source = CreciCheckSource::Search;
        let state = CreciCheckState::Waiting;
        let approved = waiting.clone().approve(state, source, &evidence, team, NOW);
        let approved = approved.unwrap();
        let reason = CreciCheckReason::Other;
        let text = Some("Dez letras, ou mais.".to_string());
        let suspended = approved.clone().suspend(true, reason, text, team, NOW);
        let suspended = suspended.unwrap().unwrap();
        let again = ask(Some(suspended.clone()));
        let unreadable = CreciCheckReason::CardUnreadable;
        let refused = again.clone().refuse(state, 4, unreadable, None, team, NOW);
        let refused = refused.unwrap();
        let event = CreciCheckEvent::asked(&again, Uuid::from_u128(5), NOW);
        for (check, event) in [
            (&approved, decided(&approved)),
            (&suspended, decided(&suspended)),
            (&again, event),
            (&refused, decided(&refused)),
        ] {
            save_alone(&pool, check, &event).await.unwrap();
            assert!(now().await.check.as_ref() == Some(check));
            let mut conn = pool.acquire().await.unwrap();
            let events = last_events(&mut conn, ana).await.unwrap();
            assert!(events.contains(&event));
        }
        assert!(now().await.check.unwrap().barred_at.is_some());

        // Made from a row that is not the one of now: nothing changes, and no event stays.
        let late = save_alone(&pool, &approved, &decided(&approved)).await;
        assert_eq!(late.err().unwrap().status().as_u16(), 409);
        assert!(now().await.check.as_ref() == Some(&refused));
        let events = last_events(&mut pool.acquire().await.unwrap(), ana).await;
        assert_eq!(events.unwrap().len(), 5);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_database_compares_a_number_as_the_rule_and_with_its_indexes(pool: PgPool) {
        let sql = format!("SELECT {COMPARABLE_NUMBER} FROM (SELECT $1::text AS creci_number) one");
        for number in ["00.123-f", "12345", " 0 0 1/20-J", "F-0123", "000"] {
            let of_the_database: String = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.clone()))
                .bind(number)
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(of_the_database, comparable_number(number), "{number}");
        }
        // The two of the migration say it exactly like this.
        let migration = include_str!("../../../migrations/20261231100000_creci_checks.sql");
        assert_eq!(migration.matches(COMPARABLE_NUMBER).count(), 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_change_of_the_profile_waits_for_who_decides(pool: PgPool) {
        let ana = profile_of_ana(&pool).await;
        let mut tx = pool.begin().await.unwrap();
        lock(&mut tx, ana).await.unwrap();

        let change = sqlx::query("UPDATE auth.broker_profiles SET creci_number = '1'");
        let change = tokio::spawn({
            let pool = pool.clone();
            async move { change.execute(&pool).await }
        });
        wait_for_a_blocked_query(&pool).await;
        assert!(!change.is_finished());
        tx.commit().await.unwrap();
        change.await.unwrap().unwrap();
    }
}
