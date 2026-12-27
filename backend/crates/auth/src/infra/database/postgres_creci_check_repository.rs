use std::collections::BTreeSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use super::creci_check_rows::{last_events, lock, read, save};
use crate::application::repositories::traits::creci_check_repository::{
    AskedFrom, CreciCheckRecord, CreciCheckRepository,
};
use crate::enterprise::entities::creci_check::{
    CheckedData, CreciCheck, CreciCheckAnswer, CreciCheckEvent,
};
use crate::enterprise::value_objects::{ProfileFile, ProfileStep};

/// What `AuthContext::creci_check` answers.
pub async fn answer(pool: &PgPool, user_id: Uuid) -> Result<CreciCheckAnswer, UseCaseError> {
    let mut conn = pool.acquire().await?;
    let compared = read(&mut conn, user_id).await?;
    let said = CheckedData::of(&compared.profile);
    Ok(compared
        .check
        .map_or(CreciCheckAnswer::NotChecked, |check| {
            check.answer(said.as_ref())
        }))
}

/// Whether any account of this person is one of these.
pub async fn takes_part(
    pool: &PgPool,
    user_id: Uuid,
    accounts: &BTreeSet<Uuid>,
) -> Result<bool, UseCaseError> {
    let accounts: Vec<Uuid> = accounts.iter().copied().collect();
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
         WHERE m.user_id = $1 AND m.workspace_id = ANY($2) AND m.deleted_at IS NULL AND w.deleted_at IS NULL)",
    )
    .bind(user_id)
    .bind(accounts)
    .fetch_one(pool)
    .await?)
}

pub struct PostgresCreciCheckRepository {
    pool: PgPool,
}

impl PostgresCreciCheckRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CreciCheckRepository for PostgresCreciCheckRepository {
    async fn find(&self, user_id: Uuid) -> Result<Option<CreciCheckRecord>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let Some(check) = read(&mut conn, user_id).await?.check else {
            return Ok(None);
        };
        let events = last_events(&mut conn, user_id).await?;
        Ok(Some(CreciCheckRecord { check, events }))
    }

    async fn ask(
        &self,
        check: &CreciCheck,
        event: &CreciCheckEvent,
        from: AskedFrom,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        // The script that closes and erases an account holds the login and then the profile, and `save` needs both.
        sqlx::query("SELECT 1 FROM auth.users WHERE id = $1 FOR KEY SHARE")
            .bind(check.user_id)
            .execute(&mut *tx)
            .await?;
        let profile = lock(&mut tx, check.user_id).await?.profile;
        let now_saved = AskedFrom {
            identification: profile.version(ProfileStep::Identification),
            creci: profile.version(ProfileStep::Creci),
        };
        // The card has no version.
        let asked_with = check.waiting.as_ref().map(|waiting| &waiting.card);
        if from != now_saved || asked_with != profile.file(ProfileFile::CreciCard) {
            return Err(UseCaseError::Conflict("profile".into()));
        }
        save(&mut tx, check, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::OffsetDateTime;

    use super::*;
    use crate::enterprise::entities::creci_check::{Evidence, Outcome};
    use crate::enterprise::value_objects::{CreciCheckReason, CreciCheckSource};
    use crate::infra::database::creci_check_rows::Compared;
    use crate::test_support::{insert_user, insert_workspace, wait_for_a_blocked_query};

    const TEAM: Uuid = Uuid::from_u128(9);

    async fn ana(pool: &PgPool) -> Uuid {
        let ana = insert_user(pool, "ana@example.com", "62900000001").await;
        sqlx::query(
            "INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, \
             identification_version, creci_number, creci_state, creci_type, creci_status, creci_version, \
             creci_card_workspace_id, creci_card_key, created_at, updated_at) \
             VALUES ($1, 'Ana Exemplo', 'Ana', 'cpf', '52998224725', 1, 'F-0001', 'GO', 'individual', 'active', 1, \
             $2, 'card', now(), now())",
        )
        .bind(ana)
        .bind(insert_workspace(pool, "52998224725").await)
        .execute(pool)
        .await
        .unwrap();
        ana
    }

    async fn set(pool: &PgPool, column_and_value: &str) {
        let sql = format!("UPDATE auth.broker_profiles SET {column_and_value}");
        let changed = sqlx::query(sqlx::AssertSqlSafe(sql)).execute(pool).await;
        assert_eq!(changed.unwrap().rows_affected(), 1);
    }

    async fn now(pool: &PgPool, user_id: Uuid) -> Compared {
        let mut conn = pool.acquire().await.unwrap();
        read(&mut conn, user_id).await.unwrap()
    }

    fn asked(compared: Compared, user_id: Uuid) -> (CreciCheck, CreciCheckEvent, AskedFrom) {
        let now = OffsetDateTime::from_unix_timestamp(clock::now().unix_timestamp()).unwrap();
        let check = CreciCheck::ask(compared.check, user_id, &compared.profile, now);
        let check = check.ok().unwrap();
        let event = CreciCheckEvent::asked(&check, Uuid::from_u128(5), now);
        let from = AskedFrom {
            identification: 1,
            creci: 1,
        };
        (check, event, from)
    }

    async fn ask(pool: &PgPool, user_id: Uuid) {
        let (check, event, from) = asked(now(pool, user_id).await, user_id);
        let repository = PostgresCreciCheckRepository::new(pool.clone());
        repository.ask(&check, &event, from).await.unwrap();
    }

    /// As our team does it: with the profile held.
    async fn decide(
        pool: &PgPool,
        user_id: Uuid,
        decide: impl FnOnce(CreciCheck, OffsetDateTime) -> CreciCheck,
    ) {
        let mut tx = pool.begin().await.unwrap();
        let check = lock(&mut tx, user_id).await.unwrap().check.unwrap();
        let check = decide(check, clock::now());
        let decision = check.decision.as_ref().unwrap();
        let event = CreciCheckEvent::decided(&check, decision, Uuid::from_u128(6));
        save(&mut tx, &check, &event).await.unwrap();
        tx.commit().await.unwrap();
    }

    async fn approve(pool: &PgPool, user_id: Uuid) {
        ask(pool, user_id).await;
        let state = now(pool, user_id).await.state();
        decide(pool, user_id, |check, now| {
            let evidence = Evidence {
                version: check.version,
                saw_same_number: false,
                same_number_now: false,
                card_opened_at: Some(now),
            };
            let source = CreciCheckSource::Search;
            let approved = check.approve(state, source, &evidence, TEAM, now);
            approved.ok().unwrap()
        })
        .await;
    }

    async fn refuse(pool: &PgPool, user_id: Uuid, code: CreciCheckReason) {
        ask(pool, user_id).await;
        let state = now(pool, user_id).await.state();
        decide(pool, user_id, |check, now| {
            let version = check.version;
            let refused = check.refuse(state, version, code, None, TEAM, now);
            refused.ok().unwrap()
        })
        .await;
    }

    async fn suspend(pool: &PgPool, user_id: Uuid) {
        decide(pool, user_id, |check, now| {
            let suspended = check.suspend(true, CreciCheckReason::Reported, None, TEAM, now);
            suspended.ok().unwrap().unwrap()
        })
        .await;
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn who_is_barred_stays_so_until_an_approval_or_the_same_data(pool: PgPool) {
        let ana = ana(&pool).await;
        let checked = CreciCheckAnswer::Checked {
            on: clock::business_date(clock::now()),
        };
        let is = async |expected: CreciCheckAnswer| {
            assert_eq!(answer(&pool, ana).await.unwrap(), expected);
        };
        is(CreciCheckAnswer::NotChecked).await;

        // Only the photo was bad: nobody leaves.
        refuse(&pool, ana, CreciCheckReason::CardUnreadable).await;
        is(CreciCheckAnswer::NotChecked).await;

        refuse(&pool, ana, CreciCheckReason::NotFound).await;
        is(CreciCheckAnswer::Barred).await;
        refuse(&pool, ana, CreciCheckReason::CardUnreadable).await;
        is(CreciCheckAnswer::Barred).await;
        approve(&pool, ana).await;
        is(checked).await;

        // Late to be checked again still counts, and so does without the card.
        let late = "UPDATE auth.creci_checks SET check_again_on = '2020-01-01'";
        sqlx::query(late).execute(&pool).await.unwrap();
        let no_card = "creci_card_key = NULL, creci_card_workspace_id = NULL";
        set(&pool, no_card).await;
        is(checked).await;
        let card = "creci_card_key = 'another', creci_card_workspace_id = (SELECT id FROM auth.workspaces)";
        set(&pool, card).await;

        set(&pool, "creci_number = 'F-0002'").await;
        is(CreciCheckAnswer::Barred).await;
        set(&pool, "creci_number = 'F-0001'").await;
        is(checked).await;

        // Asked again with other data: the copy no longer says that the approval ended.
        set(&pool, "creci_number = 'F-0002'").await;
        ask(&pool, ana).await;
        is(CreciCheckAnswer::Barred).await;

        suspend(&pool, ana).await;
        set(&pool, "creci_number = 'F-0001'").await;
        is(CreciCheckAnswer::Barred).await;
        approve(&pool, ana).await;
        is(checked).await;
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_request_made_from_what_changed_meanwhile_is_not_stored(pool: PgPool) {
        let ana = ana(&pool).await;
        let repository = PostgresCreciCheckRepository::new(pool.clone());
        let made = asked(now(&pool, ana).await, ana);
        let send = async || repository.ask(&made.0, &made.1, made.2).await;
        for (change, back) in [
            ("identification_version = 2", "identification_version = 1"),
            ("creci_version = 2", "creci_version = 1"),
            ("creci_card_key = 'another'", "creci_card_key = 'card'"),
        ] {
            set(&pool, change).await;
            let refused = send().await.unwrap_err();
            assert_eq!(refused.status().as_u16(), 409, "{change}");
            set(&pool, back).await;
        }
        assert!(repository.find(ana).await.unwrap().is_none());

        // The two clicks of a double click.
        send().await.unwrap();
        assert_eq!(send().await.unwrap_err().status().as_u16(), 409);
        let record = repository.find(ana).await.unwrap().unwrap();
        assert!(record.check == made.0 && record.events == [made.1]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_suspension_and_a_new_request_at_the_same_time_leave_the_person_barred(pool: PgPool) {
        let ana = ana(&pool).await;
        approve(&pool, ana).await;
        set(&pool, "creci_number = 'F-0002'").await;
        let (check, event, from) = asked(now(&pool, ana).await, ana);

        let mut tx = pool.begin().await.unwrap();
        let held = lock(&mut tx, ana).await.unwrap().check.unwrap();
        let asking = tokio::spawn({
            let repository = PostgresCreciCheckRepository::new(pool.clone());
            async move { repository.ask(&check, &event, from).await }
        });
        wait_for_a_blocked_query(&pool).await;
        let reported = CreciCheckReason::Reported;
        let suspended = held.suspend(true, reported, None, TEAM, clock::now());
        let suspended = suspended.ok().unwrap().unwrap();
        let decision = suspended.decision.as_ref().unwrap();
        let event = CreciCheckEvent::decided(&suspended, decision, Uuid::from_u128(6));
        save(&mut tx, &suspended, &event).await.unwrap();
        tx.commit().await.unwrap();

        let late = asking.await.unwrap();
        assert_eq!(late.unwrap_err().status().as_u16(), 409);
        let check = now(&pool, ana).await.check.unwrap();
        let outcome = check.decision.unwrap().outcome;
        assert!(matches!(outcome, Outcome::Suspended(_)));
        assert_eq!(answer(&pool, ana).await.unwrap(), CreciCheckAnswer::Barred);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_request_waits_for_the_script_that_closes_an_account(pool: PgPool) {
        let ana = ana(&pool).await;
        let (check, event, from) = asked(now(&pool, ana).await, ana);
        let mut script = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM auth.users WHERE id = $1 FOR UPDATE")
            .bind(ana)
            .execute(&mut *script)
            .await
            .unwrap();
        let asking = tokio::spawn({
            let repository = PostgresCreciCheckRepository::new(pool.clone());
            async move { repository.ask(&check, &event, from).await }
        });
        wait_for_a_blocked_query(&pool).await;

        // With the profile held by the request, each would wait for the other.
        sqlx::query("UPDATE auth.broker_profiles SET creci_version = 2")
            .execute(&mut *script)
            .await
            .unwrap();
        script.commit().await.unwrap();
        let late = asking.await.unwrap();
        assert_eq!(late.unwrap_err().status().as_u16(), 409);
    }
}
