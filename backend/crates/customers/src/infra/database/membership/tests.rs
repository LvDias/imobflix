use shared_kernel::Actor;

use super::*;
use crate::test_support::{actor, broker};

async fn end(pool: &PgPool, member: &Actor) {
    sqlx::query(
        "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
         VALUES ($1, $2, $3, $4, $3, now())",
    )
    .bind(Uuid::now_v7())
    .bind(member.workspace_id())
    .bind(member.agency_member_id())
    .bind(member.user_id())
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn who_left_neither_writes_nor_receives_and_others_go_on(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let [bia, caio] = [broker(workspace_id), broker(workspace_id)];
    let left = bia.agency_member_id().unwrap();
    begin(&pool, (&bia).into(), &[]).await.unwrap();
    end(&pool, &bia).await;

    let refused = begin(&pool, (&bia).into(), &[]).await.unwrap_err();
    assert_eq!(refused.status(), 403);
    let refused = begin(&pool, (&caio).into(), &[left]).await.unwrap_err();
    assert_eq!(refused.status(), 409);
    begin(&pool, (&caio).into(), &[]).await.unwrap();
    let individual = actor(workspace_id, &[]);
    begin(&pool, (&individual).into(), &[]).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn writes_share_the_lock_and_wait_for_a_departure_under_way(pool: PgPool) {
    let bia = broker(Uuid::now_v7());
    let member_id = bia.agency_member_id().unwrap();
    let first = begin(&pool, (&bia).into(), &[]).await.unwrap();
    let second = begin(&pool, (&bia).into(), &[]).await.unwrap();
    drop((first, second));

    let mut departure = pool.begin().await.unwrap();
    hold_for_departure(&mut departure, bia.workspace_id(), member_id, member_id)
        .await
        .unwrap();
    let leave = async {
        for _ in 0..1_000 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity \
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting == 1 {
                end(&pool, &bia).await;
                departure.commit().await.unwrap();
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the write did not wait for the departure");
    };
    let (written, ()) = tokio::join!(begin(&pool, (&bia).into(), &[]), leave);
    assert_eq!(written.unwrap_err().status(), 403);
}

/// Each one says why it can go without the lock of a membership (ADR 0003).
const WITHOUT_THE_LOCK: [(&str, &str); 36] = [
    // The person is no longer a member.
    (
        "postgres_departure_record_repository.rs",
        "answer_commission",
    ),
    ("postgres_departure_record_repository.rs", "contest"),
    ("postgres_departure_request_repository.rs", "answer"),
    ("postgres_broker_request_repository.rs", "record"),
    // Nobody signed in takes part.
    ("postgres_arrival_repository.rs", "arrive"),
    ("postgres_broker_request_repository.rs", "end_if_not_named"),
    ("postgres_broker_request_repository.rs", "remind"),
    ("postgres_broker_request_repository.rs", "settle"),
    ("postgres_departure_package_repository.rs", "files"),
    ("postgres_departure_package_repository.rs", "store"),
    ("postgres_departure_request_repository.rs", "erase_kept"),
    ("postgres_departure_request_repository.rs", "settle"),
    ("postgres_erasure_request_repository.rs", "email_sent"),
    ("postgres_erasure_request_repository.rs", "settle"),
    // A savepoint of the same transaction, which takes the erasure back when something in it was not confirmed.
    ("postgres_erasure_request_repository.rs", "settle"),
    // Another savepoint: lets the customers go and holds them again after a merge.
    ("contacts.rs", "hold_with_merged"),
    ("postgres_hold_repository.rs", "expire"),
    ("postgres_lost_file_repository.rs", "accept"),
    ("postgres_lost_file_repository.rs", "undo"),
    ("postgres_original_term_repository.rs", "erase"),
    ("postgres_original_term_repository.rs", "erase_property"),
    ("postgres_original_term_repository.rs", "erase_shared_files"),
    ("postgres_owner_notice_repository.rs", "email_sent"),
    ("postgres_property_arrival_repository.rs", "arrive"),
    ("postgres_property_arrival_repository.rs", "arrive_photo"),
    ("postgres_property_arrival_repository.rs", "give_up"),
    ("postgres_property_arrival_repository.rs", "papers"),
    ("postgres_property_copy_repository.rs", "store"),
    ("postgres_site_lead_repository.rs", "receive"),
    ("postgres_waiting_term_repository.rs", "erase_documents"),
    // Creates the stages of a new account.
    ("postgres_stage_repository.rs", "list"),
    // One snapshot, and the customer locked in it.
    ("postgres_privacy_repository.rs", "export"),
    // Read only.
    ("postgres_property_arrival_repository.rs", "photo"),
    ("postgres_departure_repository.rs", "snapshot"),
    ("postgres_departure_repository.rs", "contact"),
    ("membership.rs", "begin"),
];

#[test]
fn every_other_transaction_of_the_module_takes_the_lock() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/infra/database");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        let mut function = String::new();
        for line in text.lines().take_while(|line| *line != "mod tests {") {
            if let Some((_, rest)) = line.split_once("async fn ") {
                function = rest.split(['(', '<']).next().unwrap().to_string();
            }
            if line.contains(".begin()") || line.contains(".begin_with(") {
                found.push((name.clone(), function.clone()));
            }
        }
    }
    let mut expected = WITHOUT_THE_LOCK.map(|(file, function)| (file.into(), function.into()));
    found.sort();
    expected.sort();
    assert_eq!(found, expected);
}
