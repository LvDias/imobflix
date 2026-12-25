use super::*;
use crate::application::audit::ownership_request_event;
use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::Origin;
use crate::test_support::{actor, encryption, full_contact_data, no_properties};

#[sqlx::test(migrations = "./migrations")]
async fn another_workspace_neither_opens_answers_nor_lists_a_request(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let [workspace_id, elsewhere] = [Uuid::now_v7(), Uuid::now_v7()];
    let bia = Uuid::now_v7();
    let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
    let origin = Origin::Registered {
        ownership: Ownership::Broker,
        member_id: bia,
    };
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &contact, Some(origin))
        .await
        .unwrap();
    let repository = PostgresOwnershipRequestRepository::new(pool.clone(), no_properties());
    let manager = |workspace_id| actor(workspace_id, &[]).in_agency(Uuid::now_v7());
    let [own, foreign] = [manager(workspace_id), manager(elsewhere)];
    let team = [AgencyMember {
        id: bia,
        is_manager: false,
    }];
    let request = || NewOwnershipRequest {
        contact_id: contact.id(),
        reason: None,
        team: &team,
    };
    let audit = |step| ownership_request_event(&own, step);
    let [here, there] = [Scope::from(&own), Scope::from(&foreign)];
    let user = own.user_id();

    let refused = repository.open(there, user, request(), &audit).await;
    assert_eq!(refused.unwrap_err().status(), 404);
    let id = repository
        .open(here, user, request(), &audit)
        .await
        .unwrap();
    let cancel = OwnershipAnswer::Cancel;
    let refused = repository.answer(there, user, id, cancel, &audit).await;
    assert_eq!(refused.unwrap_err().status(), 404);
    let (filter, page) = (OwnershipRequestFilter::default(), PageRequest::default());
    assert_eq!(repository.list(there, filter, page).await.unwrap().1, 0);

    let (listed, total) = repository.list(here, filter, page).await.unwrap();
    assert_eq!((listed[0].request.id, total), (id, 1));
    assert_eq!(listed[0].request.status, RequestStatus::Open);
}
