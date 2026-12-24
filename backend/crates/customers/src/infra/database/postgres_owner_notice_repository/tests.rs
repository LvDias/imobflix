use shared_kernel::Actor;

use super::*;
use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::{Origin, Ownership};
use crate::infra::database::contacts;
use crate::infra::database::owner_notices::{Notice, tell_broker, tell_owner};
use crate::test_support::{actor, encryption, full_contact_data};

#[sqlx::test(migrations = "./migrations")]
async fn another_workspace_neither_tells_lists_nor_marks(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    let [owner, manager] = [Uuid::now_v7(), Uuid::now_v7()];
    let contact = Contact::new(ana, full_contact_data(), clock::now()).unwrap();
    let origin = Origin::Registered {
        ownership: Ownership::Broker,
        member_id: owner,
    };
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &contact, Some(origin))
        .await
        .unwrap();
    let of = |workspace_id, member_id| {
        let actor: Actor = actor(workspace_id, &[]).in_agency(member_id);
        Scope::from(&actor)
    };
    let (id, kind, now) = (contact.id(), OwnerNoticeKind::ContactEdited, clock::now());
    let told = tell_owner(
        &mut conn,
        of(bia, manager),
        id,
        kind,
        Notice::default(),
        now,
    )
    .await;
    assert!(!told.unwrap());
    let told = tell_owner(&mut conn, of(ana, owner), id, kind, Notice::default(), now).await;
    assert!(!told.unwrap());
    tell_broker(&mut conn, of(ana, owner), id, owner, (kind, false), now)
        .await
        .unwrap();
    let told = tell_owner(
        &mut conn,
        of(ana, manager),
        id,
        kind,
        Notice::default(),
        now,
    )
    .await;
    assert!(told.unwrap());

    let repository = PostgresOwnerNoticeRepository::new(pool.clone(), encryption());
    let page = PageRequest::default();
    for stranger in [of(bia, owner), of(ana, manager)] {
        assert_eq!(repository.list(stranger, false, page).await.unwrap().1, 0);
    }
    let (notices, total) = repository.list(of(ana, owner), true, page).await.unwrap();
    assert_eq!((notices[0].actor_member_id, total), (Some(manager), 1));
    let ids = [notices[0].id];
    for stranger in [of(bia, owner), of(ana, manager)] {
        repository.mark_seen(stranger, &ids).await.unwrap();
        assert_eq!(
            repository.list(of(ana, owner), true, page).await.unwrap().1,
            1
        );
    }

    let reader = NoticeReader {
        workspace_id: ana,
        member_id: owner,
    };
    assert_eq!(repository.waiting_for_email().await.unwrap(), [reader]);
    let elsewhere = NoticeReader {
        workspace_id: bia,
        ..reader
    };
    let day = clock::business_date(now);
    let claimed = repository
        .claim_email(reader, day, now)
        .await
        .unwrap()
        .unwrap();
    repository
        .email_sent(elsewhere, claimed, day, now)
        .await
        .unwrap();
    assert_eq!(repository.waiting_for_email().await.unwrap(), [reader]);
    assert!(
        repository
            .claim_email(reader, day, now)
            .await
            .unwrap()
            .is_none()
    );
    repository
        .email_sent(reader, claimed, day, now)
        .await
        .unwrap();
    assert!(repository.waiting_for_email().await.unwrap().is_empty());
}
