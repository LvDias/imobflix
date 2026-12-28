use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{PageRequest, SignedInUser, UseCaseError, clock};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::creci_check_rows::{self as rows, COMPARABLE_NUMBER, Compared};
use super::postgres_catalogue_broker_repository::raise_access_epoch;
use super::postgres_notice_repository::insert_notice;
use super::postgres_profile_repository::stored_file;
use crate::application::repositories::traits::platform_case_repository::{
    CaseEvent, CaseFacts, CaseFile, CaseView, CheckList, CheckPage, ChooseCard, Decide,
    PersonCheck, PlatformCaseRepository,
};
use crate::enterprise::entities::creci_check::{CreciCheck, CreciCheckEvent, comparable_number};
use crate::enterprise::entities::{Notice, NoticeKind, StoredFile};

const FOUND_BY_NUMBER: i64 = 20;

/// What `CreciCheck::state` compares, in the database, so that a page has only who belongs to the list.
const SAME_DATA: &str = "FROM auth.creci_checks c \
    JOIN auth.users u ON u.id = c.user_id AND u.deleted_at IS NULL \
    JOIN auth.broker_profiles p ON p.user_id = c.user_id AND p.identification_version > 0 \
    AND (p.full_name, p.professional_name, p.document_type, p.document, p.creci_number, p.creci_state, p.creci_type) \
    = (c.full_name, c.professional_name, c.document_type, c.document, c.creci_number, c.creci_state, c.creci_type)";

const WAITING: &str = "WHERE c.asked_at IS NOT NULL \
    AND (p.creci_card_workspace_id, p.creci_card_key) = (c.card_workspace_id, c.card_key)";

const DUE: &str = "WHERE c.decision = 'approved' AND c.asked_at IS NULL AND c.check_again_on <=";

pub struct PostgresPlatformCaseRepository {
    pool: PgPool,
}

impl PostgresPlatformCaseRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Everything of one answer is of the same moment.
    async fn snapshot(&self) -> Result<Transaction<'static, Postgres>, UseCaseError> {
        Ok(self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await?)
    }

    /// Who of these is still there, each with their row in the record. Nobody whose account closed meanwhile.
    async fn record_view(
        &self,
        view: CaseView,
        user_ids: &[Uuid],
        team: &SignedInUser,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let what = match view {
            CaseView::Case => "case",
            CaseView::Photo => "photo",
            CaseView::Search => "search",
        };
        Ok(sqlx::query_scalar(
            "INSERT INTO auth.creci_case_views (id, user_id, team_user_id, what, session_id, occurred_at) \
             SELECT uuidv7(), id, $2, $3, $4, $5 FROM auth.users WHERE id = ANY($1) AND deleted_at IS NULL \
             ORDER BY id FOR KEY SHARE RETURNING user_id",
        )
        .bind(user_ids)
        .bind(team.user_id)
        .bind(what)
        .bind(team.session_id)
        .bind(clock::now())
        .fetch_all(&self.pool)
        .await?)
    }

    async fn record_one(
        &self,
        view: CaseView,
        user_id: Uuid,
        team: &SignedInUser,
    ) -> Result<(), UseCaseError> {
        match self.record_view(view, &[user_id], team).await?.is_empty() {
            true => Err(not_found()),
            false => Ok(()),
        }
    }

    async fn record_empty_search(&self, team: &SignedInUser) -> Result<(), UseCaseError> {
        sqlx::query(
            "INSERT INTO auth.creci_case_views (id, team_user_id, what, session_id, occurred_at) \
             VALUES ($1, $2, 'search', $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(team.user_id)
        .bind(team.session_id)
        .bind(clock::now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

/// Of who is asking: the same login, or another one with the document of their profile or individual account.
async fn is_own(
    conn: &mut PgConnection,
    check: &CreciCheck,
    team_user_id: Uuid,
) -> Result<bool, UseCaseError> {
    let document = &check.data.document;
    let has_the_document: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM auth.broker_profiles \
         WHERE user_id = $1 AND (document_type, document) = ($2, $3)) \
         OR EXISTS (SELECT 1 FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
         WHERE m.user_id = $1 AND m.role = 'owner' AND w.kind = 'individual' \
         AND (w.holder_document_type, w.holder_document) = ($2, $3))",
    )
    .bind(team_user_id)
    .bind(document.document_type().as_str())
    .bind(document.number())
    .fetch_one(conn)
    .await?;
    Ok(has_the_document || check.user_id == team_user_id)
}

/// One by one, so that only `CreciCheck::state` says how each is: never more than 20.
async fn person_checks(
    conn: &mut PgConnection,
    user_ids: Vec<Uuid>,
    team: &SignedInUser,
) -> Result<Vec<PersonCheck>, UseCaseError> {
    let mut checks = Vec::with_capacity(user_ids.len());
    for user_id in user_ids {
        let compared = rows::read(conn, user_id).await?;
        let state = compared.state();
        let check = compared.check.ok_or_else(not_found)?;
        let is_own = is_own(conn, &check, team.user_id).await?;
        checks.push(PersonCheck {
            check,
            state,
            is_own,
        });
    }
    Ok(checks)
}

/// Whoever closes or erases the account waits for the end of this transaction, or this one for them. The address
/// of who gets the e-mail.
async fn lock_login(conn: &mut PgConnection, user_id: Uuid) -> Result<String, UseCaseError> {
    let email: Option<String> = sqlx::query_scalar(
        "SELECT email FROM auth.users WHERE id = $1 AND deleted_at IS NULL FOR KEY SHARE",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?;
    email.ok_or_else(not_found)
}

/// The login, the profile and the check, in the order of the script that closes and erases an account.
async fn lock(conn: &mut PgConnection, user_id: Uuid) -> Result<(String, Compared), UseCaseError> {
    let email = lock_login(conn, user_id).await?;
    Ok((email, rows::lock(conn, user_id).await?))
}

/// A number of only zeros is no number: it is the same as nobody's.
async fn facts(
    conn: &mut PgConnection,
    compared: Compared,
    team_user_id: Uuid,
) -> Result<CaseFacts, UseCaseError> {
    let state = compared.state();
    let check = compared.check.ok_or_else(not_found)?;
    let is_own = is_own(conn, &check, team_user_id).await?;
    let same_number = format!(
        "SELECT $2 <> '' AND (EXISTS (SELECT 1 FROM auth.creci_checks WHERE creci_state = $1 AND {COMPARABLE_NUMBER} = $2 \
         AND user_id <> $3 AND (decision = 'suspended' OR (decision = 'approved' AND asked_at IS NULL))) \
         OR EXISTS (SELECT 1 FROM auth.creci_check_events WHERE creci_state = $1 AND {COMPARABLE_NUMBER} = $2 \
         AND user_id <> $3 AND event = 'suspended'))"
    );
    let same_number: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(same_number))
        .bind(&check.data.creci_state)
        .bind(comparable_number(&check.data.creci_number))
        .bind(check.user_id)
        .fetch_one(&mut *conn)
        .await?;
    let (was_ever_approved, was_refused_or_suspended, same_document_refused, card_shown_at): (
        bool,
        bool,
        bool,
        Option<OffsetDateTime>,
    ) = sqlx::query_as(
        "SELECT coalesce(bool_or(event = 'approved'), false), \
         coalesce(bool_or(event IN ('refused', 'suspended')), false), EXISTS (SELECT 1 FROM auth.creci_checks c \
         JOIN auth.creci_check_events e ON e.user_id = c.user_id AND e.event IN ('refused', 'suspended') \
         AND e.reason IS DISTINCT FROM 'card_unreadable' \
         WHERE c.user_id <> $1 AND (c.document_type, c.document) = ($3, $4)), \
         max(occurred_at) FILTER (WHERE event = 'card_shown' AND team_user_id = $2) \
         FROM auth.creci_check_events WHERE user_id = $1",
    )
    .bind(check.user_id)
    .bind(team_user_id)
    .bind(check.data.document.document_type().as_str())
    .bind(check.data.document.number())
    .fetch_one(conn)
    .await?;
    Ok(CaseFacts {
        is_own,
        check,
        state,
        same_number,
        was_ever_approved,
        was_refused_or_suspended,
        same_document_refused,
        card_shown_at,
    })
}

/// Two people with the same number approved at the same moment would not see each other.
async fn lock_number(conn: &mut PgConnection, check: &CreciCheck) -> Result<(), UseCaseError> {
    let data = &check.data;
    let number = comparable_number(&data.creci_number);
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('auth.creci_checks:' || $1, 0))")
        .bind(format!("{}:{number}", data.creci_state))
        .execute(conn)
        .await?;
    Ok(())
}

async fn with_names(
    conn: &mut PgConnection,
    events: Vec<CreciCheckEvent>,
) -> Result<Vec<CaseEvent>, UseCaseError> {
    let team: Vec<Uuid> = events
        .iter()
        .filter_map(|event| event.team_user_id)
        .collect();
    let names: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, name FROM auth.users WHERE id = ANY($1) AND deleted_at IS NULL")
            .bind(team)
            .fetch_all(conn)
            .await?;
    let names: HashMap<Uuid, String> = names.into_iter().collect();
    Ok(events
        .into_iter()
        .map(|event| CaseEvent {
            team_user_name: event.team_user_id.and_then(|id| names.get(&id).cloned()),
            event,
        })
        .collect())
}

fn not_found() -> UseCaseError {
    UseCaseError::NotFound("creci check")
}

#[async_trait]
impl PlatformCaseRepository for PostgresPlatformCaseRepository {
    async fn list(
        &self,
        list: CheckList,
        today: Date,
        page: PageRequest,
        team: &SignedInUser,
    ) -> Result<CheckPage, UseCaseError> {
        let mut tx = self.snapshot().await?;
        let counts = format!(
            "SELECT (SELECT count(*) {SAME_DATA} {WAITING}), (SELECT count(*) {SAME_DATA} {DUE} $1)"
        );
        let (waiting, due): (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(counts))
            .bind(today)
            .fetch_one(&mut *tx)
            .await?;
        let user_ids: Vec<Uuid> = match list {
            CheckList::Waiting => {
                let page_of = format!(
                    "SELECT c.user_id {SAME_DATA} {WAITING} ORDER BY c.asked_at, c.user_id LIMIT $1 OFFSET $2"
                );
                sqlx::query_scalar(sqlx::AssertSqlSafe(page_of))
                    .bind(page.limit())
                    .bind(page.offset())
                    .fetch_all(&mut *tx)
                    .await?
            }
            CheckList::Due => {
                let page_of = format!(
                    "SELECT c.user_id {SAME_DATA} {DUE} $3 ORDER BY c.check_again_on, c.user_id LIMIT $1 OFFSET $2"
                );
                sqlx::query_scalar(sqlx::AssertSqlSafe(page_of))
                    .bind(page.limit())
                    .bind(page.offset())
                    .bind(today)
                    .fetch_all(&mut *tx)
                    .await?
            }
        };
        Ok(CheckPage {
            checks: person_checks(&mut tx, user_ids, team).await?,
            waiting: waiting.unsigned_abs(),
            due: due.unsigned_abs(),
        })
    }

    async fn search(
        &self,
        state: &str,
        number: &str,
        team: &SignedInUser,
    ) -> Result<Vec<PersonCheck>, UseCaseError> {
        let mut tx = self.snapshot().await?;
        let found = format!(
            "SELECT c.user_id FROM auth.creci_checks c \
             JOIN auth.users u ON u.id = c.user_id AND u.deleted_at IS NULL \
             WHERE c.decision IS NOT NULL AND c.user_id IN ( \
             SELECT user_id FROM auth.creci_checks WHERE creci_state = $1 AND {COMPARABLE_NUMBER} = $2 \
             UNION SELECT user_id FROM auth.creci_check_events WHERE creci_state = $1 AND {COMPARABLE_NUMBER} = $2) \
             ORDER BY c.decided_at DESC, c.user_id LIMIT $3"
        );
        let user_ids: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(found))
            .bind(state)
            .bind(number)
            .bind(FOUND_BY_NUMBER)
            .fetch_all(&mut *tx)
            .await?;
        let mut checks = person_checks(&mut tx, user_ids.clone(), team).await?;
        tx.commit().await?;
        let seen = self.record_view(CaseView::Search, &user_ids, team).await?;
        if seen.is_empty() {
            self.record_empty_search(team).await?;
        }
        checks.retain(|person| seen.contains(&person.check.user_id));
        Ok(checks)
    }

    async fn find(&self, user_id: Uuid, team: &SignedInUser) -> Result<CaseFile, UseCaseError> {
        let mut tx = self.snapshot().await?;
        let has_photo: Option<bool> = sqlx::query_scalar(
            "SELECT p.photo_key IS NOT NULL FROM auth.users u \
             LEFT JOIN auth.broker_profiles p ON p.user_id = u.id WHERE u.id = $1 AND u.deleted_at IS NULL",
        )
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?;
        let has_photo = has_photo.ok_or_else(not_found)?;
        let compared = rows::read(&mut tx, user_id).await?;
        let facts = facts(&mut tx, compared, team.user_id).await?;
        let events = rows::last_events(&mut tx, user_id).await?;
        let history = with_names(&mut tx, events).await?;
        tx.commit().await?;
        self.record_one(CaseView::Case, user_id, team).await?;
        Ok(CaseFile {
            facts,
            has_photo,
            history,
        })
    }

    async fn photo(&self, user_id: Uuid, team: &SignedInUser) -> Result<StoredFile, UseCaseError> {
        let photo: Option<(Option<Uuid>, Option<String>)> = sqlx::query_as(
            "SELECT p.photo_workspace_id, p.photo_key FROM auth.creci_checks c \
             JOIN auth.users u ON u.id = c.user_id AND u.deleted_at IS NULL \
             JOIN auth.broker_profiles p ON p.user_id = c.user_id WHERE c.user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        let photo = photo.and_then(|(workspace_id, key)| stored_file(workspace_id, key));
        let photo = photo.ok_or_else(not_found)?;
        self.record_one(CaseView::Photo, user_id, team).await?;
        Ok(photo)
    }

    async fn record_card_opened(
        &self,
        user_id: Uuid,
        team: &SignedInUser,
        choose: ChooseCard<'_>,
    ) -> Result<(StoredFile, CreciCheckEvent), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let (_, compared) = lock(&mut tx, user_id).await?;
        let facts = facts(&mut tx, compared, team.user_id).await?;
        let event =
            CreciCheckEvent::card_opened(&facts.check, team.user_id, team.session_id, clock::now());
        let card = choose(facts)?;
        rows::insert_event(&mut tx, &event).await?;
        tx.commit().await?;
        Ok((card, event))
    }

    async fn record_card_shown(&self, opened: &CreciCheckEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        lock_login(&mut tx, opened.user_id).await?;
        rows::insert_event(&mut tx, &CreciCheckEvent::card_shown(opened)).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn decide(
        &self,
        user_id: Uuid,
        team: &SignedInUser,
        decide: Decide<'_>,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let (recipient, compared) = lock(&mut tx, user_id).await?;
        if let Some(check) = &compared.check {
            lock_number(&mut tx, check).await?;
        }
        let facts = facts(&mut tx, compared, team.user_id).await?;
        let Some(check) = decide(facts)? else {
            return Ok(());
        };
        let decision = check.decision.as_ref();
        let decision =
            decision.ok_or_else(|| UseCaseError::Internal("nothing was decided".into()))?;
        let event = CreciCheckEvent::decided(&check, decision, team.session_id);
        rows::save(&mut tx, &check, &event).await?;
        let notice = Notice {
            id: Uuid::now_v7(),
            user_id,
            kind: NoticeKind::CreciCheckEnded,
            recipient,
            occurred_at: decision.decided_at,
            departure: None,
        };
        insert_notice(&mut tx, &notice).await?;
        if decision.outcome.bars() {
            raise_access_epoch(&mut tx, user_id).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
