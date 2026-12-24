use shared_kernel::Actor;

use super::*;
use crate::application::audit::{contact_assigned, ownership_reviewed};
use crate::enterprise::entities::ContactData;
use crate::enterprise::value_objects::{Origin, Ownership, WhatsApp};
use crate::test_support::{actor, encryption, full_contact_data};

async fn insert(pool: &PgPool, workspace_id: Uuid, member_id: Uuid, data: ContactData) -> Contact {
    insert_of(pool, workspace_id, member_id, Ownership::Broker, data).await
}

async fn insert_of(
    pool: &PgPool,
    workspace_id: Uuid,
    member_id: Uuid,
    ownership: Ownership,
    data: ContactData,
) -> Contact {
    let contact = Contact::new(workspace_id, data, clock::now()).unwrap();
    let origin = Origin::Registered {
        ownership,
        member_id,
    };
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &contact, Some(origin))
        .await
        .unwrap();
    contact
}

#[sqlx::test(migrations = "./migrations")]
async fn another_workspace_neither_assigns_reviews_restores_nor_lists(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    let member_id = Uuid::now_v7();
    let contact = insert(&pool, ana, member_id, full_contact_data()).await;
    let repository = PostgresOwnershipRepository::new(pool.clone(), encryption());
    let manager = |workspace_id| actor(workspace_id, &[]).in_agency(member_id);
    let [own, foreign]: [Actor; 2] = [manager(ana), manager(bia)];
    let mut data = contact.data().clone();
    data.profession = Some("Outra".into());
    data.whatsapp = WhatsApp::parse("62900000009").unwrap();
    let elsewhere = Contact::restore(contact.id(), bia, 1, contact.data().clone());
    let changed = elsewhere.updated(data, clock::now()).unwrap();
    let id = contact.id();

    let scope = Scope::from(&foreign);
    assert!(repository.find(scope, id).await.unwrap().is_none());
    let audit = |before| contact_assigned(&foreign, id, before, None);
    let assigned = repository.assign(scope, &elsewhere, None, &audit);
    assert_eq!(assigned.await.unwrap_err().status(), 409);
    let restored = repository.restore(
        scope,
        &elsewhere,
        &changed,
        DataBlock::Profession,
        audit(None).unwrap(),
    );
    assert_eq!(restored.await.unwrap_err().status(), 409);
    let audit = ownership_reviewed(&foreign, id, true).unwrap();
    let reviewed = repository.review(scope, id, true, audit).await;
    assert_eq!(reviewed.unwrap_err().status(), 404);
    let page = PageRequest::default();
    assert_eq!(
        repository.list_reviews(scope, None, page).await.unwrap().1,
        0
    );

    let (reviews, total) = repository
        .list_reviews(Scope::from(&own), None, page)
        .await
        .unwrap();
    assert_eq!((reviews[0].contact_id, total), (id, 1));
    for (owner, expected) in [(reviews[0].owner_member_id, 1), (Uuid::now_v7(), 0)] {
        let of_owner = repository.list_reviews(Scope::from(&own), Some(owner), page);
        let (reviews, total) = of_owner.await.unwrap();
        assert_eq!((reviews.len(), total), (expected, expected as u64));
    }
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(events, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_older_customer_of_the_agency_marks_and_the_mark_follows_every_change(
    pool: PgPool,
) {
    let workspace_id = Uuid::now_v7();
    let repository = PostgresOwnershipRepository::new(pool.clone(), encryption());
    let scope = Scope::everything_in(workspace_id);
    let named = |whatsapp: &str| {
        let whatsapp = WhatsApp::parse(whatsapp).unwrap();
        ContactData::named("Cliente".into(), whatsapp, clock::now())
    };
    let run = async |sql: &'static str, id: Uuid| {
        sqlx::query(sql).bind(id).execute(&pool).await.unwrap();
    };
    let marks = async || {
        let (reviews, _) = repository
            .list_reviews(scope, None, PageRequest::default())
            .await
            .unwrap();
        reviews
            .into_iter()
            .map(|review| review.older_contact_id)
            .collect::<Vec<_>>()
    };
    let member_id = Uuid::now_v7();
    let house = Ownership::Agency;
    let older = insert_of(&pool, workspace_id, member_id, house, named("62900000001")).await;
    let brought = insert(&pool, workspace_id, member_id, named("62900000001")).await;
    assert_eq!(marks().await, [Some(older.id())]);

    run(
        "UPDATE customers.contacts SET whatsapp = '+5562900000002' WHERE id = $1",
        older.id(),
    )
    .await;
    assert_eq!(marks().await, [None]);
    run(
        "UPDATE customers.contacts SET whatsapp = '+5562900000001' WHERE id = $1",
        older.id(),
    )
    .await;
    assert_eq!(marks().await, [Some(older.id())]);
    run(
        "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
        older.id(),
    )
    .await;
    assert_eq!(marks().await, [None]);

    let newer = insert_of(&pool, workspace_id, member_id, house, named("62900000001")).await;
    assert_eq!(marks().await, [None]);
    run(
        "UPDATE customers.contacts SET created_at = created_at - interval '1 day' WHERE id = $1",
        newer.id(),
    )
    .await;
    assert_eq!(marks().await, [Some(newer.id())]);
    run(
        "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
        newer.id(),
    )
    .await;
    insert(&pool, workspace_id, Uuid::now_v7(), named("62900000001")).await;
    assert_eq!(marks().await, [None, None]);
    let audit = ownership_reviewed(&actor(workspace_id, &[]), brought.id(), false).unwrap();
    shared_kernel::migrate(&pool).await.unwrap();
    repository
        .review(scope, brought.id(), false, audit)
        .await
        .unwrap();
    assert_eq!(marks().await, [None]);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_list_goes_page_by_page_from_the_newest_without_repeating(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let repository = PostgresOwnershipRepository::new(pool.clone(), encryption());
    let mut newest_first = Vec::new();
    for number in 1..=5 {
        let whatsapp = WhatsApp::parse(&format!("6290000000{number}")).unwrap();
        let data = ContactData::named("Cliente".into(), whatsapp, clock::now());
        let contact = insert(&pool, workspace_id, Uuid::now_v7(), data).await;
        newest_first.insert(0, contact.id());
    }
    let mut listed = Vec::new();
    for (page, length) in [(1, 2), (2, 2), (3, 1)] {
        let page = PageRequest::new(Some(page), Some(2)).unwrap();
        let scope = Scope::everything_in(workspace_id);
        let (reviews, total) = repository.list_reviews(scope, None, page).await.unwrap();
        assert_eq!((reviews.len(), total), (length, 5));
        listed.extend(reviews.into_iter().map(|review| review.contact_id));
    }
    assert_eq!(listed, newest_first);
}
