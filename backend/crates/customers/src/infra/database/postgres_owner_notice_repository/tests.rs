use serde_json::json;
use shared_kernel::{Actor, OutboxEvent, PROPERTY_CAPTOR_TOLD};

use super::*;
use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::{Origin, Ownership};
use crate::infra::database::contacts;
use crate::infra::database::owner_notices::{Notice, tell_broker, tell_owner};
use crate::infra::events::CaptorToldConsumer;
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

/// Each one has an id, the sections and whether it was seen.
async fn of_properties(pool: &PgPool) -> Vec<(Uuid, Vec<String>, bool)> {
    let notices = "SELECT id, fields, seen_at IS NOT NULL FROM customers.owner_notices \
                   WHERE property_id IS NOT NULL ORDER BY occurred_at, id";
    sqlx::query_as(notices).fetch_all(pool).await.unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn what_one_person_changes_in_a_property_on_a_day_is_one_notice_until_it_is_seen(
    pool: PgPool,
) {
    shared_kernel::migrate(&pool).await.unwrap();
    let consumer = CaptorToldConsumer::new(pool.clone());
    let [workspace_id, property, captor, manager] = [(); 4].map(|()| Uuid::now_v7());
    let noon =
        clock::next_business_day_start(clock::now()) + std::time::Duration::from_secs(43_200);
    let told = |by: Uuid, kind: &str, section: &str| {
        let payload = json!({ "property_id": property, "captor_member_id": captor,
            "actor_member_id": by, "kind": kind, "sections": [section] });
        let mut event = OutboxEvent::new(workspace_id, PROPERTY_CAPTOR_TOLD, payload);
        event.occurred_at = noon;
        event
    };
    let edited = |section: &str| told(manager, "property_edited", section);

    let photos: Vec<OutboxEvent> = (0..40).map(|_| edited("photos")).collect();
    let mut last = edited("data");
    last.occurred_at += std::time::Duration::from_secs(60);
    for event in photos.iter().chain([&photos[0], &last]) {
        consumer.handle(event).await.unwrap();
    }
    let (one, other) = (edited("rental"), edited("price"));
    let (one, other) = tokio::join!(consumer.handle(&one), consumer.handle(&other));
    one.and(other).unwrap();
    let sections = ["data", "photos", "price", "rental"]
        .map(String::from)
        .to_vec();
    let first = (photos[0].id, sections, false);
    assert_eq!(of_properties(&pool).await, std::slice::from_ref(&first));

    let actor: Actor = actor(workspace_id, &[]).in_agency(captor);
    let repository = PostgresOwnerNoticeRepository::new(pool.clone(), encryption());
    let scope = Scope::from(&actor);
    let page = PageRequest::default();
    let (notices, _) = repository.list(scope, true, page).await.unwrap();
    assert_eq!(notices[0].occurred_at, last.occurred_at);
    repository.mark_seen(scope, &[first.0]).await.unwrap();
    consumer.handle(&photos[0]).await.unwrap();
    assert_eq!(of_properties(&pool).await.len(), 1, "the same event");
    consumer.handle(&edited("photos")).await.unwrap();
    assert_eq!(of_properties(&pool).await.len(), 2, "after it was seen");

    let mut tomorrow = edited("photos");
    tomorrow.occurred_at += std::time::Duration::from_secs(86_400);
    let status = told(manager, "property_status_changed", "status");
    let by_another = told(Uuid::now_v7(), "property_edited", "photos");
    let mut elsewhere = edited("photos");
    elsewhere.workspace_id = Uuid::now_v7();
    for event in [&tomorrow, &status, &by_another, &elsewhere] {
        consumer.handle(event).await.unwrap();
    }
    assert_eq!(of_properties(&pool).await.len(), 6);
    let (notices, total) = repository
        .list(Scope::from(&actor), false, page)
        .await
        .unwrap();
    assert_eq!((notices.len(), total), (5, 5));
    assert!(notices.iter().all(|notice| notice.about.is_none()));

    let mut broken = edited("photos");
    broken.payload = json!({ "property_id": property });
    let refused = consumer.handle(&broken).await.unwrap_err().to_string();
    assert!(!refused.contains(&property.to_string()), "{refused}");
}
