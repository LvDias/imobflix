//! A departure and the properties of the agency at the same instant (ADR 0004).
use super::*;
use crate::tests::customer_ownership::erasure_requests::{property_of, rental_of};
use crate::tests::property_owners::anonymize;

async fn captured(pool: &PgPool, property: Uuid, belongs_to: &str, captor: Uuid) {
    let captured =
        "UPDATE properties.properties SET belongs_to = $2, captor_member_id = $3 WHERE id = $1";
    let captured = sqlx::query(captured).bind(property).bind(belongs_to);
    captured.bind(captor).execute(pool).await.unwrap();
}

/// The ones that nobody holds now.
async fn free(pool: &PgPool) -> Vec<Uuid> {
    let mut tx = pool.begin().await.unwrap();
    let free = "SELECT id FROM properties.properties ORDER BY id FOR UPDATE SKIP LOCKED";
    let free = sqlx::query_scalar(free).fetch_all(&mut *tx).await.unwrap();
    tx.rollback().await.unwrap();
    free
}

/// In two statements it would already hold one that comes after the one it waits for.
#[sqlx::test(migrations = false)]
async fn a_departure_locks_the_properties_at_once_and_by_id(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let caio_id = member_of(&pool, &caio).await;
    let [rui, tito] = [
        register(&router, &of_bia, "Rui Inventado", Some("me")).await,
        register(&router, &of_bia, "Tito Removido", Some("me")).await,
    ];
    let lia = register(&router, &of_ana, "Lia Inventada", Some("agency")).await;
    // By id: what the leaver captures comes between what their customers own or rent.
    rental_of(&pool, workspace_id, rui).await;
    let of_the_agency = property_of(&pool, workspace_id, &[lia]).await;
    let owned = property_of(&pool, workspace_id, &[rui]).await;
    let removed = property_of(&pool, workspace_id, &[]).await;
    let of_the_removed = property_of(&pool, workspace_id, &[tito]).await;
    property_of(&pool, workspace_id, &[lia]).await;
    let all = free(&pool).await;
    assert_eq!(all.len(), 6);
    for property in &all {
        captured(&pool, *property, "agency", caio_id).await;
    }
    captured(&pool, of_the_agency, "agency", bia_id).await;
    captured(&pool, removed, "captor", bia_id).await;
    assert_eq!(all[1..5], [of_the_agency, owned, removed, of_the_removed]);
    for (sql, id) in [
        (
            "UPDATE properties.properties SET deleted_at = now() WHERE id = $1",
            removed,
        ),
        (
            "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
            tito,
        ),
    ] {
        sqlx::query(sql).bind(id).execute(&pool).await.unwrap();
    }
    let mine = preview(&router, &of_bia, "").await;
    for (place, property) in all[..5].iter().enumerate() {
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM properties.properties WHERE id = $1 FOR UPDATE")
            .bind(property)
            .execute(&mut *held)
            .await
            .unwrap();
        let (left, free) = tokio::join!(
            start_leaving(&app, workspace_id, &bia, bia_id, version(&mine)),
            async {
                wait_for_a_lock(&pool).await;
                let free = free(&pool).await;
                held.commit().await.unwrap();
                free
            }
        );
        assert_eq!(free, all[place + 1..], "{place}");
        left.unwrap().rollback().await.unwrap();
    }
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
}

#[derive(Clone, Copy, Debug)]
enum Write {
    Anonymize,
    Merge,
    Close,
}

/// Each one takes customers, deals and then the property, as the departure does.
#[sqlx::test(migrations = false)]
async fn a_departure_and_a_write_that_reaches_its_properties_wait_for_each_other(pool: PgPool) {
    both_orders(&pool, Write::Anonymize, "emptied").await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_merge_of_an_owner_wait_for_each_other(pool: PgPool) {
    both_orders(&pool, Write::Merge, "of the one that stays").await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_the_sale_of_its_property_wait_for_each_other(pool: PgPool) {
    both_orders(&pool, Write::Close, "sold").await;
}

/// Bia leaves before the write, and Caio after it. Both writes are saved.
async fn both_orders(pool: &PgPool, write: Write, expected: &str) {
    let app = app_role_pool(pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(pool).await;
    let of_ana = ana.sign_in(&router).await;
    for (leaver, leaves_first) in [(bia, true), (caio, false)] {
        let case = format!("{write:?}, departure first: {leaves_first}");
        let session = leaver.sign_in(&router).await;
        let leaver_id = member_of(pool, &leaver).await;
        let rui = register(&router, &of_ana, "Rui Inventado", Some("agency")).await;
        let kept = register(&router, &of_ana, "Rui Repetido", Some("agency")).await;
        let property = property_of(pool, workspace_id, &[rui]).await;
        captured(pool, property, "agency", leaver_id).await;
        let buyer = register(&router, &of_ana, "Lia Inventada", Some("agency")).await;
        let sale = closing_questions::sale_of(&router, &of_ana, buyer).await;
        sqlx::query("UPDATE customers.deals SET property_id = $1 WHERE id = $2")
            .bind(property)
            .bind(sale)
            .execute(pool)
            .await
            .unwrap();
        let mine = preview(&router, &session, "").await;
        let writes = async {
            match write {
                Write::Anonymize => {
                    let rui = rui.to_string();
                    let status = anonymize(&router, &of_ana, &rui, "Rui Inventado").await;
                    assert_eq!(status, 204, "{case}");
                }
                Write::Merge => {
                    let uri = format!("/api/contacts/{kept}/merge");
                    let body = json!({ "version": 1, "other_id": rui, "other_version": 1 });
                    let (status, answer) = call(&router, &of_ana, "POST", &uri, body).await;
                    assert_eq!(status, 200, "{case} {answer}");
                }
                Write::Close => closing_questions::close(&router, &of_ana, sale).await,
            }
        };
        let leaves = leave(&app, workspace_id, &leaver, leaver_id, version(&mine));
        let left = if leaves_first {
            one_behind_the_other(pool, leaves, writes).await.0
        } else {
            one_behind_the_other(pool, writes, leaves).await.1
        };
        left.unwrap_or_else(|error| panic!("{case}: {error}"));
        let saved: String = sqlx::query_scalar(
            "SELECT CASE WHEN p.anonymized_at IS NOT NULL THEN 'emptied' \
             WHEN EXISTS (SELECT 1 FROM properties.owners WHERE contact_id = $2) THEN 'of the one that stays' \
             WHEN EXISTS (SELECT 1 FROM customers.closing_owners WHERE contact_id = $3) THEN 'sold' \
             ELSE 'as before' END FROM properties.properties p WHERE p.id = $1",
        )
        .bind(property)
        .bind(kept)
        .bind(rui)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(saved, expected, "{case}");
        let ended: i64 =
            sqlx::query_scalar("SELECT count(*) FROM customers.departures WHERE member_id = $1")
                .bind(leaver_id)
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(ended, 1, "{case}");
    }
}
