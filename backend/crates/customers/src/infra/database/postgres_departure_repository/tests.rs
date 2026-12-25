use shared_kernel::clock;

use super::*;
use crate::enterprise::entities::{Contact, StayReason};
use crate::enterprise::value_objects::{Origin, Ownership};
use crate::test_support::{
    actor, encryption, full_contact_data, insert_contact, insert_deal, no_properties,
};

#[sqlx::test(migrations = "./migrations")]
async fn another_workspace_reads_nothing_of_who_leaves(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let [own, foreign] = [Uuid::now_v7(), Uuid::now_v7()];
    let leaver = Leaver {
        member_id: Uuid::now_v7(),
        user_id: Uuid::now_v7(),
    };
    let contact = Contact::new(own, full_contact_data(), clock::now()).unwrap();
    let origin = Origin::Registered {
        ownership: Ownership::Broker,
        member_id: leaver.member_id,
    };
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &contact, Some(origin))
        .await
        .unwrap();
    let repository = PostgresDepartureRepository::new(pool.clone(), encryption(), no_properties());

    for (workspace_id, expected) in [(own, 1), (foreign, 0)] {
        let reader = Scope::from(&actor(workspace_id, &[]).in_agency(Uuid::now_v7()));
        let snapshot = repository.snapshot(reader, leaver, None).await.unwrap();
        assert_eq!(snapshot.contacts.len(), expected);
        assert_eq!(snapshot.reviews.0, expected as i64);
        let detail = repository.contact(reader, leaver, contact.id()).await;
        assert_eq!(detail.unwrap().is_some(), expected == 1);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn who_was_taken_out_of_a_deal_is_still_someone_else_in_it(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let leaver = Leaver {
        member_id: Uuid::now_v7(),
        user_id: Uuid::now_v7(),
    };
    let mine = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let caio = insert_contact(&pool, workspace_id, "Caio Inventado").await;
    let deal = insert_deal(&pool, &[&mine]).await;
    for sql in [
        "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = $4 WHERE id = $2 AND $1 <> $3",
        "INSERT INTO customers.contact_documents (id, workspace_id, deal_id, kind, file_name, storage_key, \
         content_type, size_bytes, sender_member_id, created_at, updated_at) \
         SELECT $2, $1, $3, 'other', 'rg.pdf', 'contact-documents/rg.pdf', 'application/pdf', 2, $4, now(), now()",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(mine.id())
            .bind(deal.id())
            .bind(leaver.member_id)
            .execute(&pool)
            .await
            .unwrap();
    }
    let repository = PostgresDepartureRepository::new(pool.clone(), encryption(), no_properties());
    let seen = async || {
        let reader = Scope::everything_in(workspace_id);
        let detail = repository.contact(reader, leaver, mine.id()).await.unwrap();
        let detail = detail.unwrap();
        (detail.files[0].at_departure.stays(), detail.has_mixed_deal)
    };
    assert_eq!(seen().await, (None, false));

    sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, deal_id, contact_id, kind, details, occurred_at, \
         created_at, updated_at) VALUES ($1, $2, $3, $4, 'party_removed', $5, now(), now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(deal.id())
    .bind(caio.id())
    .bind(serde_json::json!({ "role": { "role": "seller" } }))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(seen().await, (Some(StayReason::NamesSomeoneElse), true));

    // A customer another broker brought is as much someone else as one of the agency.
    for (owner, expected) in [
        (Uuid::now_v7(), (Some(StayReason::NamesSomeoneElse), true)),
        (leaver.member_id, (None, false)),
    ] {
        sqlx::query(
            "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = $2 WHERE id = $1",
        )
        .bind(caio.id())
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(seen().await, expected);
    }
}
