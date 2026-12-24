use shared_kernel::clock;

use super::*;
use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::{Origin, Ownership};
use crate::test_support::{actor, encryption, full_contact_data};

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
    let repository = PostgresDepartureRepository::new(pool.clone(), encryption());

    for (workspace_id, expected) in [(own, 1), (foreign, 0)] {
        let reader = Scope::from(&actor(workspace_id, &[]).in_agency(Uuid::now_v7()));
        let snapshot = repository.snapshot(reader, leaver, None).await.unwrap();
        assert_eq!(snapshot.contacts.len(), expected);
        assert_eq!(snapshot.reviews.0, expected as i64);
        let detail = repository.contact(reader, leaver, contact.id()).await;
        assert_eq!(detail.unwrap().is_some(), expected == 1);
    }
}
