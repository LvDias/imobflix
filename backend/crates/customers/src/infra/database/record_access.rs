use std::collections::HashMap;

use shared_kernel::{Actor, UseCaseError};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::scope::{sees_contact, sees_deal};
use crate::application::scope::Scope;

/// The last time that somebody of each record was anonymized. In a deal, anybody who is or was
/// in it, because its timeline still names who left.
pub type LastAnonymized = HashMap<Uuid, Option<OffsetDateTime>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordLock {
    Held(LastAnonymized),
    Moved,
}

#[derive(Debug, Clone, Copy)]
pub struct RecordIds<'a> {
    pub contacts: &'a [Uuid],
    pub deals: &'a [Uuid],
}

/// Only the ones that this person sees. A removed record counts as live, and a merged customer
/// answers as the one that stayed.
pub async fn records_seen(
    conn: &mut PgConnection,
    actor: &Actor,
    ids: RecordIds<'_>,
) -> Result<LastAnonymized, UseCaseError> {
    if actor.require("customer:read").is_err() {
        return Ok(LastAnonymized::new());
    }
    let scope = Scope::from(actor);
    let sql = last_anonymized(&sees_contact("kept", 4), &sees_deal("d", 5));
    let seen: Vec<(Uuid, Option<OffsetDateTime>)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(ids.contacts)
        .bind(ids.deals)
        .bind(scope.only_member())
        .bind(scope.only_user())
        .fetch_all(conn)
        .await?;
    Ok(seen.into_iter().collect())
}

/// Until the transaction ends, none of these people can be anonymized nor merged.
/// `Moved` asks for a new transaction: a merge or a change of the deal came in between.
pub async fn lock_records(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: RecordIds<'_>,
) -> Result<RecordLock, UseCaseError> {
    let kept = kept_people(conn, workspace_id, ids).await?;
    sqlx::query(
        "SELECT id FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2) \
         ORDER BY id FOR SHARE",
    )
    .bind(workspace_id)
    .bind(&kept)
    .execute(&mut *conn)
    .await?;
    if kept_people(conn, workspace_id, ids).await? != kept {
        return Ok(RecordLock::Moved);
    }
    let sql = last_anonymized("TRUE", "TRUE");
    let locked: Vec<(Uuid, Option<OffsetDateTime>)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(ids.contacts)
        .bind(ids.deals)
        .fetch_all(conn)
        .await?;
    Ok(RecordLock::Held(locked.into_iter().collect()))
}

fn people_of(deal: &str) -> String {
    format!(
        "SELECT p.contact_id FROM customers.deal_parties p \
         WHERE p.workspace_id = $1 AND p.deal_id {deal} \
         UNION SELECT a.contact_id FROM customers.activities a WHERE a.workspace_id = $1 \
         AND a.deal_id {deal} AND a.contact_id IS NOT NULL AND a.deleted_at IS NULL"
    )
}

fn last_anonymized(sees_contact: &str, sees_deal: &str) -> String {
    let people = people_of("= d.id");
    format!(
        "SELECT c.id, greatest(c.anonymized_at, kept.anonymized_at) FROM customers.contacts c \
         JOIN customers.contacts kept ON kept.workspace_id = c.workspace_id \
         AND kept.id = coalesce(c.merged_into_id, c.id) \
         WHERE c.workspace_id = $1 AND c.id = ANY ($2) AND {sees_contact} \
         UNION ALL SELECT d.id, (SELECT max(c.anonymized_at) FROM customers.contacts c \
         WHERE c.workspace_id = $1 AND c.id IN ({people})) \
         FROM customers.deals d WHERE d.workspace_id = $1 AND d.id = ANY ($3) AND {sees_deal}"
    )
}

async fn kept_people(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: RecordIds<'_>,
) -> Result<Vec<Uuid>, UseCaseError> {
    let people = people_of("= ANY ($3)");
    let sql = format!(
        "SELECT DISTINCT coalesce(c.merged_into_id, c.id) AS kept FROM customers.contacts c \
         WHERE c.workspace_id = $1 AND (c.id = ANY ($2) OR c.id IN ({people})) ORDER BY kept"
    );
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(ids.contacts)
        .bind(ids.deals)
        .fetch_all(conn)
        .await?)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sqlx::PgPool;
    use tokio::time::{sleep, timeout};

    use super::*;
    use crate::test_support::{actor, broker, insert_contact, insert_deal};

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Found {
        Hidden,
        Anonymized,
        Visible,
        Moved,
    }
    use Found::{Anonymized, Hidden, Moved, Visible};

    fn found(records: &LastAnonymized, id: Uuid) -> Found {
        match records.get(&id) {
            None => Hidden,
            Some(Some(_)) => Anonymized,
            Some(None) => Visible,
        }
    }

    async fn run(conn: &mut PgConnection, sql: &'static str, ids: [Uuid; 2]) {
        let query = sqlx::query(sql).bind(ids[0]).bind(ids[1]);
        assert!(query.execute(conn).await.unwrap().rows_affected() > 0);
    }

    const MERGE: &str =
        "UPDATE customers.contacts SET merged_into_id = $2, deleted_at = now() WHERE id = $1";
    const ANONYMIZE: &str = "UPDATE customers.contacts SET anonymized_at = now(), \
         deleted_at = coalesce(deleted_at, now()) WHERE id IN ($1, $2)";
    const GIVE: &str = "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = $2, \
         assignee_member_id = $2 WHERE id = $1";

    async fn access(pool: &PgPool, actor: &Actor, contact: Uuid, deal: Uuid) -> [Found; 2] {
        let mut conn = pool.acquire().await.unwrap();
        let ids = RecordIds {
            contacts: &[contact],
            deals: &[deal],
        };
        let seen = records_seen(&mut conn, actor, ids).await.unwrap();
        [contact, deal].map(|id| found(&seen, id))
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_removed_record_stays_and_an_anonymized_one_is_told_only_to_who_sees_it(
        pool: PgPool,
    ) {
        let workspace_id = Uuid::now_v7();
        let contact = insert_contact(&pool, workspace_id, "Ana Exemplo").await;
        let deal = insert_deal(&pool, &[&contact]).await;
        let (id, deal_id) = (contact.id(), deal.id());
        let ana = actor(workspace_id, &["customer:read"]);
        let mine = broker(workspace_id);
        let colleague = broker(workspace_id);
        let mut conn = pool.acquire().await.unwrap();
        run(&mut conn, GIVE, [id, mine.agency_member_id().unwrap()]).await;
        run(
            &mut conn,
            "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
             SELECT workspace_id, id, $2, 9 FROM customers.deals WHERE id = $1",
            [deal_id, mine.user_id()],
        )
        .await;
        let stranger = actor(Uuid::now_v7(), &["customer:read"]);
        let no_customers = Actor::new(
            ana.user_id(),
            workspace_id,
            vec!["customer:read_all".into()],
            ana.channel(),
        );
        let check = async |expected| {
            for sees in [&ana, &mine] {
                assert_eq!(access(&pool, sees, id, deal_id).await, [expected; 2]);
            }
            for blind in [&colleague, &stranger, &no_customers] {
                assert_eq!(access(&pool, blind, id, deal_id).await, [Hidden; 2]);
            }
        };

        check(Visible).await;
        run(
            &mut conn,
            "WITH gone AS (UPDATE customers.deals SET deleted_at = now() WHERE id = $2) \
             UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
            [id, deal_id],
        )
        .await;
        check(Visible).await;
        run(&mut conn, ANONYMIZE, [id, id]).await;
        check(Anonymized).await;
        assert_eq!(access(&pool, &ana, deal_id, id).await, [Hidden; 2]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_deal_answers_for_who_left_it_also_to_who_does_not_see_that_customer(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let stays = insert_contact(&pool, workspace_id, "Ana Exemplo").await;
        let left = insert_contact(&pool, workspace_id, "Bruno Exemplo").await;
        let deal = insert_deal(&pool, &[&stays]).await;
        let mine = broker(workspace_id);
        let mut conn = pool.acquire().await.unwrap();
        run(
            &mut conn,
            "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
             SELECT workspace_id, id, $2, 9 FROM customers.deals WHERE id = $1",
            [deal.id(), mine.user_id()],
        )
        .await;
        run(
            &mut conn,
            "INSERT INTO customers.activities (id, workspace_id, contact_id, deal_id, kind, details, \
             occurred_at, created_at, updated_at) SELECT gen_random_uuid(), workspace_id, $2, id, \
             'party_removed', '{\"role\":{\"role\":\"buyer\"}}', now(), now(), now() \
             FROM customers.deals WHERE id = $1",
            [deal.id(), left.id()],
        )
        .await;
        let seen = access(&pool, &mine, left.id(), deal.id()).await;
        assert_eq!(seen, [Hidden, Visible]);
        let deals = [deal.id()];
        let ids = RecordIds {
            contacts: &[],
            deals: &deals,
        };
        let mut chat = pool.begin().await.unwrap();
        let locked = lock_records(&mut chat, workspace_id, ids).await.unwrap();
        assert!(matches!(locked, RecordLock::Held(_)));
        let mut erasure = pool.begin().await.unwrap();
        let waits = run(&mut erasure, ANONYMIZE, [left.id(); 2]);
        assert!(timeout(Duration::from_millis(300), waits).await.is_err());
        chat.rollback().await.unwrap();
        erasure.rollback().await.unwrap();
        run(&mut conn, ANONYMIZE, [left.id(); 2]).await;
        let seen = access(&pool, &mine, left.id(), deal.id()).await;
        assert_eq!(seen, [Hidden, Anonymized]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_merged_customer_answers_as_the_one_that_stayed(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let gone = insert_contact(&pool, workspace_id, "Bruno Exemplo").await;
        let kept = insert_contact(&pool, workspace_id, "Bruno Exemplo").await;
        let [before, after] = [broker(workspace_id), broker(workspace_id)];
        let mut conn = pool.acquire().await.unwrap();
        for (contact, broker) in [(&gone, &before), (&kept, &after)] {
            let member = broker.agency_member_id().unwrap();
            run(&mut conn, GIVE, [contact.id(), member]).await;
        }
        let of = async |actor: &Actor| access(&pool, actor, gone.id(), Uuid::nil()).await[0];
        assert_eq!([of(&before).await, of(&after).await], [Visible, Hidden]);
        run(&mut conn, MERGE, [gone.id(), kept.id()]).await;
        assert_eq!([of(&before).await, of(&after).await], [Hidden, Visible]);
        run(&mut conn, ANONYMIZE, [gone.id(), kept.id()]).await;
        assert_eq!([of(&before).await, of(&after).await], [Hidden, Anonymized]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_lock_and_an_anonymization_wait_for_each_other_without_a_deadlock(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let gone = insert_contact(&pool, workspace_id, "Carla Exemplo").await;
        let kept = insert_contact(&pool, workspace_id, "Carla Exemplo").await;
        let deal = insert_deal(&pool, &[&kept]).await;
        assert!(gone.id() < kept.id());
        let merged = [gone.id(), kept.id()];
        run(&mut pool.acquire().await.unwrap(), MERGE, merged).await;
        let links = [
            (vec![gone.id()], vec![]),
            (vec![kept.id()], vec![]),
            (vec![], vec![deal.id()]),
        ];
        let lock = async |conn: &mut PgConnection, link: &(Vec<Uuid>, Vec<Uuid>)| {
            let ids = RecordIds {
                contacts: &link.0,
                deals: &link.1,
            };
            match lock_records(conn, workspace_id, ids).await.unwrap() {
                RecordLock::Held(locked) => {
                    found(&locked, *link.0.iter().chain(&link.1).next().unwrap())
                }
                RecordLock::Moved => Moved,
            }
        };

        for link in &links {
            let mut chat = pool.begin().await.unwrap();
            assert_eq!(lock(&mut chat, link).await, Visible);
            let mut erasure = pool.begin().await.unwrap();
            let waits = run(&mut erasure, ANONYMIZE, merged);
            assert!(timeout(Duration::from_millis(300), waits).await.is_err());
            // The update still waits in Postgres. Left behind, it would take the rows in the middle of the next part.
            chat.rollback().await.unwrap();
            erasure.rollback().await.unwrap();
        }

        for link in &links {
            let mut erasure = pool.begin().await.unwrap();
            run(&mut erasure, ANONYMIZE, [kept.id(), kept.id()]).await;
            let mut chat = pool.begin().await.unwrap();
            let (locked, ()) = tokio::join!(lock(&mut chat, link), async {
                sleep(Duration::from_millis(300)).await;
                run(&mut erasure, ANONYMIZE, [gone.id(), gone.id()]).await;
                erasure.commit().await.unwrap();
            });
            assert_eq!(locked, Anonymized);
            chat.rollback().await.unwrap();
            let undo = "UPDATE customers.contacts SET anonymized_at = NULL WHERE id IN ($1, $2)";
            run(&mut pool.acquire().await.unwrap(), undo, merged).await;
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_merge_in_the_middle_asks_to_start_again(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let gone = insert_contact(&pool, workspace_id, "Diego Exemplo").await;
        let kept = insert_contact(&pool, workspace_id, "Diego Exemplo").await;
        let contacts = [gone.id()];
        let ids = RecordIds {
            contacts: &contacts,
            deals: &[],
        };
        let mut merge = pool.begin().await.unwrap();
        run(&mut merge, MERGE, [gone.id(), kept.id()]).await;
        let mut chat = pool.begin().await.unwrap();
        let (locked, ()) = tokio::join!(lock_records(&mut chat, workspace_id, ids), async {
            sleep(Duration::from_millis(300)).await;
            merge.commit().await.unwrap();
        });
        assert_eq!(locked.unwrap(), RecordLock::Moved);
        chat.rollback().await.unwrap();
        let mut chat = pool.begin().await.unwrap();
        let again = lock_records(&mut chat, workspace_id, ids).await.unwrap();
        assert!(matches!(again, RecordLock::Held(_)));
    }
}
