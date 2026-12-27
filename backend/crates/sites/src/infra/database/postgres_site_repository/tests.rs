use shared_kernel::{AuditAction, AuditEntry};

use super::*;
use crate::application::audit::site_changed;
use crate::application::fakes::{address, encryption, open_site, owner};

fn event(site: &Site) -> OutboxEvent {
    let before = Site::not_saved(site.workspace_id, site.user_id, site.created_at);
    let event = site_changed(&owner(site.workspace_id), &before, site);
    event.unwrap().unwrap()
}

async fn ready(pool: &PgPool) -> PostgresSiteRepository {
    shared_kernel::migrate(pool).await.unwrap();
    crate::migrate(pool).await.unwrap();
    PostgresSiteRepository::new(pool.clone(), encryption())
}

async fn move_to(repository: &PostgresSiteRepository, site: &Site, to: &str) -> Site {
    let now = site.updated_at + time::Duration::SECOND;
    let moved = site.clone().moved_to(address(to), now).unwrap();
    let moved = moved.next_version(now);
    let is_saved = repository.save_address(&moved, &event(&moved)).await;
    assert!(is_saved.unwrap());
    moved
}

#[sqlx::test(migrations = false)]
async fn a_site_comes_back_as_it_was_saved_and_only_to_its_account(pool: PgPool) {
    let repository = ready(&pool).await;
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    let site = Site {
        headline: Some("Casas em Goiânia".into()),
        accent: Accent::Blue,
        portrait: Some(Portrait {
            key: Uuid::new_v4(),
            source: "photos/first.jpg".into(),
            sizes: vec![PortraitSize {
                width: 160,
                height: 120,
            }],
        }),
        ..open_site(ana, "ana-exemplo")
    };
    assert!(repository.save_address(&site, &event(&site)).await.unwrap());
    let key = site.portrait.as_ref().unwrap().key;
    for found in [
        repository.find(ana).await,
        repository.find_by_address(&address("ana-exemplo")).await,
        repository.find_by_portrait(key).await,
    ] {
        assert_eq!(found.unwrap().as_ref(), Some(&site));
    }
    assert_eq!(repository.find(bia).await.unwrap(), None);
    assert_eq!(
        repository.find_by_address(&address("ana")).await.unwrap(),
        None
    );

    let plain = Site {
        headline: None,
        whatsapp: None,
        portrait: None,
        ..site.clone()
    };
    let plain = plain.turned(false, site.updated_at);
    let plain = plain.next_version(site.updated_at + time::Duration::SECOND);
    repository.save(&plain, &event(&plain)).await.unwrap();
    assert_eq!(repository.find(ana).await.unwrap(), Some(plain.clone()));

    let foreign = Site {
        workspace_id: bia,
        ..plain.next_version(site.updated_at)
    };
    let refused = repository.save(&foreign, &event(&foreign)).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
}

#[sqlx::test(migrations = false)]
async fn an_old_version_saves_nothing_nor_its_audit(pool: PgPool) {
    let repository = ready(&pool).await;
    let account = Uuid::now_v7();
    let first = open_site(account, "ana-exemplo");
    assert!(
        repository
            .save_address(&first, &event(&first))
            .await
            .unwrap()
    );
    let twin = Site {
        headline: Some("Outra".into()),
        ..open_site(account, "outro-nome")
    };
    let again = repository.save_address(&twin, &event(&twin)).await;
    assert!(matches!(again, Err(UseCaseError::Conflict(_))));
    let stale = repository.save(&twin, &event(&twin)).await;
    assert!(matches!(stale, Err(UseCaseError::Conflict(_))));

    assert_eq!(repository.find(account).await.unwrap(), Some(first.clone()));
    let events: Vec<OutboxEvent> = sqlx::query_as("SELECT * FROM kernel.outbox")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
    let entry = AuditEntry::from_event(&events[0]).unwrap();
    assert_eq!(entry.action, AuditAction::Created.as_str());
    let audit = entry.changes().to_string();
    for private in ["ana-exemplo", "62900000000"] {
        assert!(!audit.contains(private), "{audit}");
    }

    let next = |headline: &str| Site {
        version: 2,
        headline: Some(headline.into()),
        ..first.clone()
    };
    let (kept, late) = (next("Primeira"), next("Atrasada"));
    repository.save(&kept, &event(&kept)).await.unwrap();
    let lost = repository.save(&late, &event(&late)).await;
    assert!(matches!(lost, Err(UseCaseError::Conflict(_))));
    assert_eq!(repository.find(account).await.unwrap(), Some(kept));
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(events, 2);
}

#[sqlx::test(migrations = false)]
async fn an_address_that_was_of_somebody_is_never_of_another_one(pool: PgPool) {
    let repository = ready(&pool).await;
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    let first = open_site(ana, "ana-exemplo");
    assert!(
        repository
            .save_address(&first, &event(&first))
            .await
            .unwrap()
    );
    let moved = move_to(&repository, &first, "ana-imoveis").await;
    let old = repository.find_by_address(&address("ana-exemplo")).await;
    assert_eq!(old.unwrap(), Some(moved.clone()));

    let asked = ["ana-imoveis", "livre", "ana-exemplo"].map(address);
    let free = |account| repository.available(account, &asked);
    assert_eq!(free(bia).await.unwrap(), [address("livre")]);
    assert_eq!(free(ana).await.unwrap(), asked);
    for taken in ["ana-exemplo", "ana-imoveis"] {
        let site = open_site(bia, taken);
        let is_saved = repository.save_address(&site, &event(&site)).await;
        assert!(!is_saved.unwrap(), "{taken}");
        assert_eq!(repository.find(bia).await.unwrap(), None);
    }

    let back = move_to(&repository, &moved, "ana-exemplo").await;
    assert_eq!(back.address_changes.len(), 2);
    assert_eq!(repository.find(ana).await.unwrap(), Some(back));
}

#[sqlx::test(migrations = false)]
async fn an_erased_account_leaves_only_a_hash_and_its_addresses_stay_taken(pool: PgPool) {
    let repository = ready(&pool).await;
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    let first = open_site(ana, "ana-exemplo");
    assert!(
        repository
            .save_address(&first, &event(&first))
            .await
            .unwrap()
    );
    move_to(&repository, &first, "ana-imoveis").await;
    let kept = open_site(bia, "bia-exemplo");
    assert!(repository.save_address(&kept, &event(&kept)).await.unwrap());

    let mut tx = pool.begin().await.unwrap();
    erase_site(&mut tx, &encryption(), ana).await.unwrap();
    erase_site(&mut tx, &encryption(), ana).await.unwrap();
    tx.commit().await.unwrap();

    let left: Vec<String> = sqlx::query_scalar(
        "SELECT to_jsonb(s)::text FROM sites.sites s UNION ALL \
         SELECT to_jsonb(a)::text FROM sites.addresses a UNION ALL \
         SELECT encode(address_hash, 'escape') FROM sites.retired_addresses",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(left.len(), 4);
    assert!(left.iter().all(|row| !row.contains("ana-")), "{left:?}");
    assert_eq!(repository.find(bia).await.unwrap(), Some(kept.clone()));

    for old in ["ana-exemplo", "ana-imoveis"] {
        let old = address(old);
        assert_eq!(repository.find_by_address(&old).await.unwrap(), None);
        let free = repository.available(bia, std::slice::from_ref(&old)).await;
        assert_eq!(free.unwrap(), []);
        let moved = kept.clone().moved_to(old, kept.updated_at).unwrap();
        let moved = moved.next_version(kept.updated_at);
        let is_saved = repository.save_address(&moved, &event(&moved)).await;
        assert!(!is_saved.unwrap());
    }
    assert_eq!(repository.find(bia).await.unwrap(), Some(kept));
}

#[sqlx::test(migrations = false)]
async fn two_accounts_that_ask_for_one_address_at_once_do_not_both_get_it(pool: PgPool) {
    let repository = ready(&pool).await;
    let sites = [(); 6].map(|()| open_site(Uuid::now_v7(), "ana-exemplo"));
    let events = sites.each_ref().map(event);
    let [a, b, c, d, e, f] = &sites;
    let save = |site, position: usize| repository.save_address(site, &events[position]);
    let saved = tokio::join!(
        save(a, 0),
        save(b, 1),
        save(c, 2),
        save(d, 3),
        save(e, 4),
        save(f, 5)
    );
    let saved = [saved.0, saved.1, saved.2, saved.3, saved.4, saved.5];
    let winners = saved.into_iter().filter(|saved| *saved.as_ref().unwrap());
    assert_eq!(winners.count(), 1);
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM sites.sites")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 1);
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_an_address_out_of_the_rule_and_a_colour_that_does_not_exist(
    pool: PgPool,
) {
    let repository = ready(&pool).await;
    let site = open_site(Uuid::now_v7(), "ana-exemplo");
    assert!(repository.save_address(&site, &event(&site)).await.unwrap());
    for refused in [
        "ab",
        "-ana",
        "ana-",
        "ana--x",
        "Ana",
        "123",
        "1-2",
        "joão",
        "a/b",
        &"a".repeat(41),
    ] {
        let sql = "UPDATE sites.addresses SET address = $1";
        let result = sqlx::query(sql).bind(refused).execute(&pool).await;
        assert!(result.is_err(), "{refused}");
    }
    for accent in Accent::ALL {
        let sql = "UPDATE sites.sites SET accent = $1";
        let result = sqlx::query(sql).bind(accent.as_str()).execute(&pool).await;
        assert!(result.is_ok(), "{accent:?}");
    }
    let result = sqlx::query("UPDATE sites.sites SET accent = 'teal'");
    assert!(result.execute(&pool).await.is_err());
}
