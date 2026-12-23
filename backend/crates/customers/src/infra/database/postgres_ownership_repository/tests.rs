use shared_kernel::Actor;

use super::*;
use crate::application::audit::{contact_assigned, ownership_reviewed};
use crate::enterprise::entities::ContactData;
use crate::enterprise::value_objects::{Origin, Ownership, WhatsApp};
use crate::test_support::{actor, encryption, full_contact_data};

async fn insert(pool: &PgPool, workspace_id: Uuid, member_id: Uuid, data: ContactData) -> Contact {
    let contact = Contact::new(workspace_id, data, clock::now()).unwrap();
    let origin = Origin::Registered {
        ownership: Ownership::Broker,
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
    let audit = contact_assigned(&foreign, id, None).unwrap();
    let assigned = repository.assign(scope, &elsewhere, None, audit.clone());
    assert_eq!(assigned.await.unwrap_err().status(), 409);
    let restored = repository.restore(scope, &elsewhere, &changed, DataBlock::Profession, audit);
    assert_eq!(restored.await.unwrap_err().status(), 409);
    let audit = ownership_reviewed(&foreign, id, true).unwrap();
    let reviewed = repository.review(scope, id, true, audit).await;
    assert_eq!(reviewed.unwrap_err().status(), 404);
    let page = PageRequest::default();
    assert_eq!(repository.list_reviews(scope, page).await.unwrap().1, 0);

    let (reviews, total) = repository
        .list_reviews(Scope::from(&own), page)
        .await
        .unwrap();
    assert_eq!((reviews[0].contact_id, total), (id, 1));
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(events, 0);
}
