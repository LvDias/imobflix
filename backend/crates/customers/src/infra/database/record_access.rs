use shared_kernel::{Actor, UseCaseError};
use sqlx::PgConnection;
use uuid::Uuid;

use super::scope::{sees_contact, sees_deal};
use crate::application::scope::Scope;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordAccess {
    Hidden,
    Anonymized,
    Visible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordLock {
    Held,
    Anonymized,
    Moved,
}

#[derive(Debug, Clone, Copy)]
pub struct RecordIds<'a> {
    pub contacts: &'a [Uuid],
    pub deals: &'a [Uuid],
}

/// Removed records count as live. An unknown id is hidden, like the one of another account.
pub async fn record_access(
    conn: &mut PgConnection,
    actor: &Actor,
    ids: RecordIds<'_>,
) -> Result<Vec<(Uuid, RecordAccess)>, UseCaseError> {
    let scope = Scope::from(actor);
    let [sees_contact, sees_deal] = [sees_contact("kept", 5), sees_deal("d", 6)];
    let seen: Vec<(Uuid, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.id, num_nonnulls(c.anonymized_at, kept.anonymized_at) > 0 FROM customers.contacts c \
         JOIN customers.contacts kept ON kept.workspace_id = c.workspace_id \
         AND kept.id = coalesce(c.merged_into_id, c.id) \
         WHERE $4 AND c.workspace_id = $1 AND c.id = ANY ($2) AND {sees_contact} \
         UNION ALL SELECT d.id, EXISTS (SELECT 1 FROM customers.deal_parties p \
         JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
         WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id AND c.anonymized_at IS NOT NULL) \
         FROM customers.deals d WHERE $4 AND d.workspace_id = $1 AND d.id = ANY ($3) AND {sees_deal}"
    )))
    .bind(scope.workspace_id())
    .bind(ids.contacts)
    .bind(ids.deals)
    .bind(actor.require("customer:read").is_ok())
    .bind(scope.only_member())
    .bind(scope.only_user())
    .fetch_all(conn)
    .await?;
    let access_of = |id: Uuid| match seen.iter().find(|(seen, _)| *seen == id) {
        None => RecordAccess::Hidden,
        Some((_, true)) => RecordAccess::Anonymized,
        Some((_, false)) => RecordAccess::Visible,
    };
    let ids = ids.contacts.iter().chain(ids.deals);
    Ok(ids.map(|id| (*id, access_of(*id))).collect())
}

/// Until the transaction ends, none of these people can be anonymized nor merged.
/// `Moved` asks for a new transaction: a merge or a change of the deal came in between.
pub async fn lock_records(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: RecordIds<'_>,
) -> Result<RecordLock, UseCaseError> {
    let before = kept_people(conn, workspace_id, ids).await?;
    let kept: Vec<Uuid> = before.iter().map(|(id, _)| *id).collect();
    sqlx::query(
        "SELECT id FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2) \
         ORDER BY id FOR SHARE",
    )
    .bind(workspace_id)
    .bind(&kept)
    .execute(&mut *conn)
    .await?;
    let now = kept_people(conn, workspace_id, ids).await?;
    Ok(if now.iter().any(|(_, is_anonymized)| *is_anonymized) {
        RecordLock::Anonymized
    } else if now.iter().map(|(id, _)| *id).ne(kept) {
        RecordLock::Moved
    } else {
        RecordLock::Held
    })
}

async fn kept_people(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: RecordIds<'_>,
) -> Result<Vec<(Uuid, bool)>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT kept.id, bool_or(num_nonnulls(c.anonymized_at, kept.anonymized_at) > 0) \
         FROM customers.contacts c \
         JOIN customers.contacts kept ON kept.workspace_id = c.workspace_id \
         AND kept.id = coalesce(c.merged_into_id, c.id) \
         WHERE c.workspace_id = $1 AND (c.id = ANY ($2) OR c.id IN (SELECT p.contact_id \
         FROM customers.deal_parties p WHERE p.workspace_id = $1 AND p.deal_id = ANY ($3))) \
         GROUP BY kept.id ORDER BY kept.id",
    )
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

    use super::RecordAccess::{Anonymized, Hidden, Visible};
    use super::*;
    use crate::test_support::{actor, broker, insert_contact, insert_deal};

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

    async fn access(pool: &PgPool, actor: &Actor, contact: Uuid, deal: Uuid) -> [RecordAccess; 2] {
        let mut conn = pool.acquire().await.unwrap();
        let ids = RecordIds {
            contacts: &[contact],
            deals: &[deal],
        };
        let found = record_access(&mut conn, actor, ids).await.unwrap();
        assert_eq!([found[0].0, found[1].0], [contact, deal]);
        [found[0].1, found[1].1]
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
            lock_records(conn, workspace_id, ids).await.unwrap()
        };

        for link in &links {
            let mut chat = pool.begin().await.unwrap();
            assert_eq!(lock(&mut chat, link).await, RecordLock::Held);
            let mut erasure = pool.begin().await.unwrap();
            let waits = run(&mut erasure, ANONYMIZE, merged);
            assert!(timeout(Duration::from_millis(300), waits).await.is_err());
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
            assert_eq!(locked, RecordLock::Anonymized);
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
        assert_eq!(again, RecordLock::Held);
    }
}
