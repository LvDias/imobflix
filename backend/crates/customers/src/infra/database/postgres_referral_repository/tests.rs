use shared_kernel::Actor;
use time::macros::date;

use super::*;
use crate::application::audit::referral_event;
use crate::enterprise::entities::{Contact, Deal, ReferralState};
use crate::test_support::{actor, broker, insert_contact, insert_deal};

async fn repository(pool: &PgPool) -> PostgresReferralRepository {
    shared_kernel::migrate(pool).await.unwrap();
    PostgresReferralRepository::new(pool.clone())
}

fn of(contact: &Contact, referrer: &Contact) -> ReferralToSave {
    ReferralToSave {
        contact_id: contact.id(),
        referrer_id: referrer.id(),
        note: Some("Vizinha dela".into()),
        version: None,
        reason: None,
    }
}

async fn save(
    repository: &PostgresReferralRepository,
    who: &Actor,
    referral: ReferralToSave,
) -> Result<(), UseCaseError> {
    let audit = |change| referral_event(who, change);
    repository
        .save(who.into(), who.user_id(), referral, &audit)
        .await
}

async fn remove(
    repository: &PostgresReferralRepository,
    who: &Actor,
    contact: &Contact,
    version: i64,
) -> Result<(), UseCaseError> {
    let audit = |change| referral_event(who, change);
    let reason = "Engano".to_string();
    repository
        .remove(
            who.into(),
            who.user_id(),
            contact.id(),
            version,
            reason,
            &audit,
        )
        .await
}

async fn set_validity(
    repository: &PostgresReferralRepository,
    who: &Actor,
    contact: &Contact,
    version: i64,
    reason: Option<&str>,
) -> Result<(), UseCaseError> {
    let audit = |change| referral_event(who, change);
    let reason = reason.map(String::from);
    repository
        .set_validity(
            who.into(),
            who.user_id(),
            contact.id(),
            version,
            reason,
            &audit,
        )
        .await
}

async fn whole(
    repository: &PostgresReferralRepository,
    who: &Actor,
    contact: &Contact,
) -> Referral {
    let found = repository.find(who.into(), contact.id()).await.unwrap();
    let Some(ShownReferral::Whole(referral)) = found else {
        panic!("{found:?}");
    };
    *referral
}

async fn state_for(
    repository: &PostgresReferralRepository,
    who: &Actor,
    contact: &Contact,
) -> ReferralState {
    whole(repository, who, contact).await.state
}

async fn run(pool: &PgPool, sql: &'static str, id: Uuid) {
    let done = sqlx::query(sql).bind(id).execute(pool).await.unwrap();
    assert_ne!(done.rows_affected(), 0, "{sql}");
}

async fn give(pool: &PgPool, contact: &Contact, who: &Actor) {
    sqlx::query(
        "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = $2 WHERE id = $1",
    )
    .bind(contact.id())
    .bind(who.agency_member_id())
    .execute(pool)
    .await
    .unwrap();
}

async fn assign(pool: &PgPool, deal: &Deal, who: &Actor) {
    sqlx::query(
        "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) VALUES ($1, $2, $3, 0)",
    )
    .bind(deal.workspace_id())
    .bind(deal.id())
    .bind(who.user_id())
    .execute(pool)
    .await
    .unwrap();
}

/// As the closing records it, `minutes` after now.
async fn close(pool: &PgPool, deal: &Deal, minutes: i32) {
    sqlx::query(
        "WITH closing AS (UPDATE customers.deals SET closing_id = id, \
         closed_on = ((now() + make_interval(mins => $2)) AT TIME ZONE 'America/Sao_Paulo')::date \
         WHERE id = $1 RETURNING workspace_id, id) \
         INSERT INTO customers.activities (id, workspace_id, deal_id, kind, occurred_at, created_at, updated_at) \
         SELECT gen_random_uuid(), workspace_id, id, 'deal_closed', now() + make_interval(mins => $2), now(), now() \
         FROM closing",
    )
    .bind(deal.id())
    .bind(minutes)
    .execute(pool)
    .await
    .unwrap();
}

fn refused(result: Result<(), UseCaseError>) -> (u16, Option<String>, String) {
    let error = result.unwrap_err();
    let body = error.body().error;
    (error.status().as_u16(), body.field, body.message)
}

async fn events(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT payload::text FROM kernel.outbox ORDER BY occurred_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_state_comes_from_the_deals_after_the_referral(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    let referrer = insert_contact(&pool, ana.workspace_id(), "Rosa Indica").await;
    let referred = insert_contact(&pool, ana.workspace_id(), "Davi Chega").await;
    let before = insert_deal(&pool, &[&referred]).await;
    close(&pool, &before, -5).await;
    save(&repository, &ana, of(&referred, &referrer))
        .await
        .unwrap();
    let state = async || state_for(&repository, &ana, &referred).await;
    assert_eq!(state().await, ReferralState::Received);

    let deal = insert_deal(&pool, &[&referred]).await;
    assert_eq!(state().await, ReferralState::InProgress);
    let lose =
        "UPDATE customers.deals SET loss_reason = 'price', lost_on = current_date WHERE id = $1";
    run(&pool, lose, deal.id()).await;
    assert_eq!(state().await, ReferralState::NotAdvanced);

    let other = insert_deal(&pool, &[&referred]).await;
    close(&pool, &other, 5).await;
    assert_eq!(state().await, ReferralState::Succeeded);
    let reopen = "UPDATE customers.deals SET closing_id = NULL, closed_on = NULL WHERE id = $1";
    run(&pool, reopen, other.id()).await;
    assert_eq!(state().await, ReferralState::InProgress);

    // The day of the closing is typed: one of yesterday recorded only now does not count.
    let yesterday =
        "UPDATE customers.deals SET closing_id = id, closed_on = current_date - 2 WHERE id = $1";
    run(&pool, yesterday, other.id()).await;
    assert_eq!(state().await, ReferralState::NotAdvanced);

    set_validity(&repository, &ana, &referred, 1, Some("Já era cliente"))
        .await
        .unwrap();
    let marked = whole(&repository, &ana, &referred).await;
    assert_eq!(marked.state, ReferralState::Invalid);
    assert_eq!(marked.invalid_reason.as_deref(), Some("Já era cliente"));
    let again = set_validity(&repository, &ana, &referred, 2, Some("Outro")).await;
    assert_eq!(refused(again).0, 409);
    set_validity(&repository, &ana, &referred, 2, None)
        .await
        .unwrap();
    let marked = whole(&repository, &ana, &referred).await;
    assert_eq!(
        (marked.state, marked.invalid_reason),
        (ReferralState::NotAdvanced, None)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn it_keeps_that_somebody_else_wrote_in_it(pool: PgPool) {
    let repository = repository(&pool).await;
    let bia = actor(Uuid::now_v7(), &[]);
    let ana = actor(bia.workspace_id(), &[]);
    let rosa = insert_contact(&pool, bia.workspace_id(), "Rosa Indica").await;
    let noted = insert_contact(&pool, bia.workspace_id(), "Davi Chega").await;
    let marked = insert_contact(&pool, bia.workspace_id(), "Lia Chega").await;
    let has_other_author = async |contact: &Contact| -> bool {
        sqlx::query_scalar("SELECT has_other_author FROM customers.referrals WHERE contact_id = $1")
            .bind(contact.id())
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let note = |contact, version| ReferralToSave {
        version: Some(version),
        ..of(contact, &rosa)
    };
    for contact in [&noted, &marked] {
        save(&repository, &bia, of(contact, &rosa)).await.unwrap();
        save(&repository, &bia, note(contact, 1)).await.unwrap();
        set_validity(&repository, &bia, contact, 2, Some("Engano"))
            .await
            .unwrap();
        assert!(!has_other_author(contact).await);
    }

    save(&repository, &ana, note(&noted, 3)).await.unwrap();
    set_validity(&repository, &ana, &marked, 3, None)
        .await
        .unwrap();
    for contact in [&noted, &marked] {
        assert!(has_other_author(contact).await);
        save(&repository, &bia, note(contact, 4)).await.unwrap();
        assert!(has_other_author(contact).await, "also after she writes");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn it_says_when_the_customer_was_there_before_and_when_it_is_old(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    let referrer = insert_contact(&pool, ana.workspace_id(), "Rosa Indica").await;
    let referred = insert_contact(&pool, ana.workspace_id(), "Davi Chega").await;
    save(&repository, &ana, of(&referred, &referrer))
        .await
        .unwrap();
    let new = whole(&repository, &ana, &referred).await;
    assert_eq!((new.registered_on, new.is_old), (None, false));
    assert_eq!(new.recorded_by, ana.user_id());

    let earlier = "UPDATE customers.contacts SET created_at = '2024-03-05 02:00Z' WHERE id = $1";
    run(&pool, earlier, referred.id()).await;
    let long_ago = "UPDATE customers.referrals SET recorded_at = now() - interval '12 months 1 day' WHERE contact_id = $1";
    run(&pool, long_ago, referred.id()).await;
    let shown = whole(&repository, &ana, &referred).await;
    assert_eq!(shown.registered_on, Some(date!(2024 - 03 - 04)));
    assert!(!shown.is_old, "it has no open deal");
    insert_deal(&pool, &[&referred]).await;
    assert!(whole(&repository, &ana, &referred).await.is_old);
}

#[sqlx::test(migrations = "./migrations")]
async fn changing_and_removing_ask_for_the_version_and_the_reason_and_leave_only_ids(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    let [rosa, bento, davi] = [
        insert_contact(&pool, ana.workspace_id(), "Rosa Indica").await,
        insert_contact(&pool, ana.workspace_id(), "Bento Indica").await,
        insert_contact(&pool, ana.workspace_id(), "Davi Chega").await,
    ];
    save(&repository, &ana, of(&davi, &rosa)).await.unwrap();
    let recorded = whole(&repository, &ana, &davi).await;
    set_validity(&repository, &ana, &davi, 1, Some("Já era cliente"))
        .await
        .unwrap();
    let change = |version, reason: Option<&str>| ReferralToSave {
        version,
        reason: reason.map(String::from),
        ..of(&davi, &bento)
    };

    assert_eq!(
        refused(save(&repository, &ana, change(None, None)).await).0,
        409
    );
    assert_eq!(
        refused(save(&repository, &ana, change(Some(1), None)).await).0,
        409
    );
    let (status, field, _) = refused(save(&repository, &ana, change(Some(2), None)).await);
    assert_eq!((status, field.as_deref()), (422, Some("reason")));
    save(
        &repository,
        &ana,
        change(Some(2), Some("Disse o nome errado")),
    )
    .await
    .unwrap();

    let changed = whole(&repository, &ana, &davi).await;
    assert_eq!(changed.referrer.id, Some(bento.id()));
    assert_eq!(changed.state, ReferralState::Received);
    assert_eq!(changed.recorded_at, recorded.recorded_at);

    let note = ReferralToSave {
        note: None,
        ..change(Some(3), None)
    };
    save(&repository, &ana, note).await.unwrap();
    assert_eq!(whole(&repository, &ana, &davi).await.note, None);
    assert_eq!(refused(remove(&repository, &ana, &davi, 3).await).0, 409);
    remove(&repository, &ana, &davi, 4).await.unwrap();
    let left = repository.find((&ana).into(), davi.id()).await.unwrap();
    assert_eq!(left, None);
    assert_eq!(refused(remove(&repository, &ana, &davi, 5).await).0, 409);

    let history: Vec<(String, String, Uuid)> = sqlx::query_as(
        "SELECT kind, details::text, author_id FROM customers.activities WHERE contact_id = $1 ORDER BY id",
    )
    .bind(davi.id())
    .fetch_all(&pool)
    .await
    .unwrap();
    let kinds: Vec<&str> = history.iter().map(|(kind, ..)| kind.as_str()).collect();
    assert_eq!(kinds, ["referral_changed", "referral_removed"]);
    assert!(history[0].1.contains(&rosa.id().to_string()));
    assert!(history[0].1.contains(&bento.id().to_string()));
    let events = events(&pool).await;
    assert_eq!(events.len(), 5);
    for text in history.iter().map(|(_, text, _)| text).chain(&events) {
        for typed in [
            "Rosa", "Bento", "Davi", "Vizinha", "errado", "Engano", "Já era",
        ] {
            assert!(!text.contains(typed), "{typed}: {text}");
        }
    }
    assert!(history.iter().all(|(.., author)| *author == ana.user_id()));
}

#[sqlx::test(migrations = "./migrations")]
async fn only_another_customer_that_the_writer_sees_can_have_referred(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let [bia, caio] = [broker(workspace_id), broker(workspace_id)];
    let [mine, removed, gone, anonymized, of_caio, davi] = [
        insert_contact(&pool, workspace_id, "Rosa").await,
        insert_contact(&pool, workspace_id, "Removida").await,
        insert_contact(&pool, workspace_id, "Que saiu").await,
        insert_contact(&pool, workspace_id, "Apagada").await,
        insert_contact(&pool, workspace_id, "Do Caio").await,
        insert_contact(&pool, workspace_id, "Davi").await,
    ];
    let elsewhere = insert_contact(&pool, Uuid::now_v7(), "De outra conta").await;
    for contact in [&mine, &removed, &gone, &anonymized, &davi] {
        give(&pool, contact, &bia).await;
    }
    give(&pool, &of_caio, &caio).await;
    for (sql, contact) in [
        (
            "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
            &removed,
        ),
        (
            "UPDATE customers.contacts SET transferred_at = now() WHERE id = $1",
            &gone,
        ),
        (
            "UPDATE customers.contacts SET deleted_at = now(), anonymized_at = now() WHERE id = $1",
            &anonymized,
        ),
    ] {
        run(&pool, sql, contact.id()).await;
    }
    let unknown = ReferralToSave {
        referrer_id: Uuid::now_v7(),
        ..of(&davi, &mine)
    };
    let expected = refused(save(&repository, &bia, unknown).await);
    assert_eq!(
        (expected.0, expected.1.as_deref()),
        (422, Some("referrer_id"))
    );
    for referrer in [&davi, &removed, &gone, &anonymized, &of_caio, &elsewhere] {
        assert_eq!(
            refused(save(&repository, &bia, of(&davi, referrer)).await),
            expected
        );
    }
    for contact in [&removed, &gone, &of_caio, &elsewhere] {
        assert_eq!(
            refused(save(&repository, &bia, of(contact, &mine)).await).0,
            404
        );
    }
    assert!(events(&pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn who_does_not_see_who_referred_learns_only_that_there_is_one(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let ana = actor(workspace_id, &[]).in_agency(Uuid::now_v7());
    let [bia, caio] = [broker(workspace_id), broker(workspace_id)];
    let [both, of_caio, for_both, for_caio] = [
        insert_contact(&pool, workspace_id, "Rosa").await,
        insert_contact(&pool, workspace_id, "Nome do Caio").await,
        insert_contact(&pool, workspace_id, "Davi").await,
        insert_contact(&pool, workspace_id, "Téo").await,
    ];
    for contact in [&both, &for_both, &for_caio] {
        give(&pool, contact, &bia).await;
    }
    give(&pool, &of_caio, &caio).await;
    save(&repository, &ana, of(&for_both, &both)).await.unwrap();
    save(&repository, &ana, of(&for_caio, &of_caio))
        .await
        .unwrap();

    let seen = repository.find((&bia).into(), for_both.id()).await.unwrap();
    assert!(matches!(seen, Some(ShownReferral::Whole(_))));
    let hidden = repository.find((&bia).into(), for_caio.id()).await.unwrap();
    assert_eq!(hidden, Some(ShownReferral::Hidden));
    for contact in [&for_both, &for_caio] {
        let missing = repository.find((&caio).into(), contact.id()).await;
        assert_eq!(missing.unwrap_err().status(), 404);
    }
    assert_eq!(
        whole(&repository, &ana, &for_caio).await.referrer.name,
        "Nome do Caio"
    );

    // The same answer whoever is named, and also when the guess is right.
    let guess = |referrer: &Contact, version| ReferralToSave {
        version,
        ..of(&for_caio, referrer)
    };
    let expected = refused(save(&repository, &bia, guess(&both, None)).await);
    assert_eq!((expected.0, expected.1.as_deref()), (409, None));
    let nobody = ReferralToSave {
        referrer_id: Uuid::now_v7(),
        ..guess(&both, Some(1))
    };
    for answer in [
        save(&repository, &bia, guess(&of_caio, None)).await,
        save(&repository, &bia, guess(&of_caio, Some(1))).await,
        save(&repository, &bia, guess(&for_caio, Some(1))).await,
        save(&repository, &bia, nobody).await,
        remove(&repository, &bia, &for_caio, 1).await,
        remove(&repository, &bia, &for_caio, 9).await,
        set_validity(&repository, &bia, &for_caio, 1, Some("Não")).await,
    ] {
        assert_eq!(refused(answer), expected);
    }

    // Who referred left with a broker: the line stays for who sees everything, without what was typed.
    run(
        &pool,
        "UPDATE customers.contacts SET transferred_at = now() WHERE id = $1",
        both.id(),
    )
    .await;
    let gone = whole(&repository, &ana, &for_both).await;
    assert_eq!(gone.referrer.name, "Cliente que saiu da imobiliária");
    assert_eq!((gone.referrer.id, gone.note), (None, None));
    let hidden = repository.find((&bia).into(), for_both.id()).await.unwrap();
    assert_eq!(hidden, Some(ShownReferral::Hidden));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_ones_made_are_listed_and_counted_only_with_what_the_reader_sees(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let ana = actor(workspace_id, &[]).in_agency(Uuid::now_v7());
    let bia = broker(workspace_id);
    let [rosa, davi, teo, removed] = [
        insert_contact(&pool, workspace_id, "Rosa").await,
        insert_contact(&pool, workspace_id, "Davi").await,
        insert_contact(&pool, workspace_id, "Téo").await,
        insert_contact(&pool, workspace_id, "Removida").await,
    ];
    give(&pool, &rosa, &bia).await;
    give(&pool, &davi, &bia).await;
    for contact in [&davi, &teo, &removed] {
        save(&repository, &ana, of(contact, &rosa)).await.unwrap();
    }
    run(
        &pool,
        "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
        removed.id(),
    )
    .await;
    let closed = insert_deal(&pool, &[&davi]).await;
    close(&pool, &closed, 5).await;
    let page = |number| PageRequest::new(Some(number), Some(1)).unwrap();
    let list = async |who: &Actor, number| {
        let (made, counts) = repository
            .list_made(who.into(), rosa.id(), page(number))
            .await
            .unwrap();
        let made: Vec<_> = made
            .into_iter()
            .map(|made| (made.name, made.state))
            .collect();
        (made, counts.sent, counts.succeeded)
    };

    let received = |name: &str| vec![(name.to_string(), ReferralState::Received)];
    assert_eq!(list(&ana, 1).await, (received("Téo"), 2, 1));
    let succeeded = vec![("Davi".to_string(), ReferralState::Succeeded)];
    assert_eq!(list(&ana, 2).await, (succeeded.clone(), 2, 1));
    // The broker is not in the deal that closed.
    assert_eq!(list(&bia, 1).await, (received("Davi"), 1, 0));
    assert_eq!(
        state_for(&repository, &bia, &davi).await,
        ReferralState::Received
    );
    assign(&pool, &closed, &bia).await;
    assert_eq!(list(&bia, 1).await, (succeeded, 1, 1));

    let elsewhere = Scope::everything_in(Uuid::now_v7());
    let missing = repository.list_made(elsewhere, rosa.id(), page(1)).await;
    assert_eq!(missing.err().unwrap().status(), 404);
    let missing = repository.list_made((&bia).into(), teo.id(), page(1)).await;
    assert_eq!(missing.err().unwrap().status(), 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn of_two_people_recording_at_once_the_second_is_told(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    let [rosa, bento, davi] = [
        insert_contact(&pool, ana.workspace_id(), "Rosa").await,
        insert_contact(&pool, ana.workspace_id(), "Bento").await,
        insert_contact(&pool, ana.workspace_id(), "Davi").await,
    ];
    let [first, second] = tokio::join!(
        save(&repository, &ana, of(&davi, &rosa)),
        save(&repository, &ana, of(&davi, &bento)),
    )
    .into();
    let (saved, lost) = match (first, second) {
        (Ok(()), lost) => (&rosa, lost),
        (lost, Ok(())) => (&bento, lost),
        (Err(first), Err(second)) => panic!("{first:?} {second:?}"),
    };
    assert_eq!(refused(lost).0, 409);
    let found = whole(&repository, &ana, &davi).await;
    assert_eq!(found.referrer.id, Some(saved.id()));
    assert_eq!(events(&pool).await.len(), 1);
}
