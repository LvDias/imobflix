use std::time::{Duration, Instant};

use shared_kernel::Actor;

use super::*;
use crate::application::audit::property_search_event;
use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::SearchedCategory;
use crate::test_support::{actor, broker, insert_contact};

async fn repository(pool: &PgPool) -> PostgresPropertySearchRepository {
    shared_kernel::migrate(pool).await.unwrap();
    PostgresPropertySearchRepository::new(pool.clone())
}

fn whole() -> PropertySearch {
    PropertySearch {
        purpose: Some(SearchPurpose::Sale),
        state: Some("GO".into()),
        city: Some("Goiânia".into()),
        districts: vec!["Setor Bueno".into(), "Marista".into()],
        categories: vec![SearchedCategory::House],
        bedrooms_from: Some(3),
        price_from_cents: Some(100),
        price_to_cents: Some(200),
    }
}

/// It satisfies `whole` in every field, at both ends of the price.
fn offer() -> PropertyOffer {
    PropertyOffer {
        id: Uuid::now_v7(),
        code: "IM-0001".into(),
        title: "Casa Inventada".into(),
        is_available: true,
        is_for_sale: true,
        is_for_rent: false,
        category: SearchedCategory::House,
        state: "GO".into(),
        city: "GOIANIA".into(),
        district: "setor  bueno".into(),
        bedrooms: Some(3),
        sale_price_cents: Some(200),
        rent_cents: None,
    }
}

async fn save(
    repository: &PostgresPropertySearchRepository,
    who: &Actor,
    contact: &Contact,
    search: PropertySearch,
    version: Option<i64>,
) -> Result<(), UseCaseError> {
    let id = contact.id();
    let audit = |fields: &[&'static str]| property_search_event(who, id, fields);
    repository
        .save(who.into(), who.user_id(), id, search, version, &audit)
        .await
}

async fn names(
    repository: &PostgresPropertySearchRepository,
    who: &Actor,
    offer: &PropertyOffer,
) -> (Vec<String>, u64) {
    let listed = repository.list_searching(who.into(), offer, PageRequest::default());
    let (contacts, total) = listed.await.unwrap();
    let mut names: Vec<_> = contacts.into_iter().map(|contact| contact.name).collect();
    names.sort();
    (names, total)
}

async fn give(pool: &PgPool, contact: &Contact, who: &Actor) {
    let given =
        "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = $2 WHERE id = $1";
    let given = sqlx::query(given)
        .bind(contact.id())
        .bind(who.agency_member_id());
    given.execute(pool).await.unwrap();
}

async fn events(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT payload::text FROM kernel.outbox ORDER BY occurred_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_lost_answer_is_accepted_and_a_change_from_before_is_not(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    let eva = insert_contact(&pool, ana.workspace_id(), "Eva Inventada").await;
    let found = async || repository.find((&ana).into(), eva.id()).await.unwrap();
    assert_eq!(found().await, None);
    // Nothing to write.
    let empty = PropertySearch::default();
    save(&repository, &ana, &eva, empty.clone(), None)
        .await
        .unwrap();
    assert_eq!(found().await, None);

    for _ in 0..2 {
        save(&repository, &ana, &eva, whole(), None).await.unwrap();
        let stored = found().await.unwrap();
        assert_eq!((stored.search, stored.version), (whole(), 1));
    }
    let other = PropertySearch {
        bedrooms_from: Some(2),
        ..whole()
    };
    let refused = save(&repository, &ana, &eva, other.clone(), None).await;
    assert_eq!(refused.unwrap_err().status(), 409);
    save(&repository, &ana, &eva, other, Some(1)).await.unwrap();
    // Emptied, it keeps its version: a screen from before does not bring it back.
    save(&repository, &ana, &eva, empty.clone(), Some(2))
        .await
        .unwrap();
    let refused = save(&repository, &ana, &eva, whole(), Some(1)).await;
    assert_eq!(refused.unwrap_err().status(), 409);
    let stored = found().await.unwrap();
    assert_eq!((stored.search, stored.version), (empty, 3));

    let events = events(&pool).await;
    assert_eq!(events.len(), 3, "{events:?}");
    assert!(events[1].contains("bedrooms_from"));
    assert!(events.iter().all(|event| !event.contains("Goiânia")));
}

/// The mark keeps the search with the agency when its first author leaves.
#[sqlx::test(migrations = "./migrations")]
async fn a_search_that_somebody_else_wrote_in_stays_marked(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    let bia = actor(ana.workspace_id(), &[]);
    let eva = insert_contact(&pool, ana.workspace_id(), "Eva Inventada").await;
    let steps = [(&ana, false), (&ana, false), (&bia, true), (&ana, true)];
    for (n, (who, expected)) in (0i16..).zip(steps) {
        let search = PropertySearch {
            bedrooms_from: Some(n + 1),
            ..Default::default()
        };
        let version = (n > 0).then_some(i64::from(n));
        save(&repository, who, &eva, search, version).await.unwrap();
        let marked =
            "SELECT has_other_author FROM customers.property_searches WHERE contact_id = $1";
        let marked: bool = sqlx::query_scalar(marked)
            .bind(eva.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(marked, expected, "step {n}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn two_people_who_write_the_first_search_at_once_never_lose_one_in_silence(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    for round in 0..10 {
        let eva = insert_contact(&pool, ana.workspace_id(), "Eva Inventada").await;
        let of = |bedrooms| PropertySearch {
            bedrooms_from: Some(bedrooms),
            ..Default::default()
        };
        let (one, other) = tokio::join!(
            save(&repository, &ana, &eva, of(1), None),
            save(&repository, &ana, &eva, of(2), None)
        );
        let results = [one, other].map(|saved| saved.map_err(|error| error.status().as_u16()));
        assert!(results.contains(&Ok(())), "{round} {results:?}");
        assert!(results.contains(&Err(409)), "{round} {results:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_property_suits_only_who_has_every_filled_field_satisfied(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    let eva = insert_contact(&pool, ana.workspace_id(), "Eva Inventada").await;
    save(&repository, &ana, &eva, whole(), None).await.unwrap();
    let suits = async |offer: PropertyOffer| names(&repository, &ana, &offer).await.1 == 1;
    assert!(suits(offer()).await);
    let at_the_lowest = PropertyOffer {
        sale_price_cents: Some(100),
        bedrooms: Some(9),
        ..offer()
    };
    assert!(suits(at_the_lowest).await);
    let for_both = PropertyOffer {
        is_for_rent: true,
        rent_cents: Some(5),
        ..offer()
    };
    assert!(suits(for_both).await, "the price is the one of the sale");
    for (refused, reason) in [
        (
            PropertyOffer {
                is_for_sale: false,
                is_for_rent: true,
                rent_cents: Some(150),
                ..offer()
            },
            "only for rent, at a rent inside the range of the sale",
        ),
        (
            PropertyOffer {
                category: SearchedCategory::Townhouse,
                ..offer()
            },
            "kind",
        ),
        (
            PropertyOffer {
                state: "SP".into(),
                ..offer()
            },
            "a city of the same name in another state",
        ),
        (
            PropertyOffer {
                city: "Anápolis".into(),
                ..offer()
            },
            "city",
        ),
        (
            PropertyOffer {
                district: "Bueno".into(),
                ..offer()
            },
            "district",
        ),
        (
            PropertyOffer {
                bedrooms: Some(2),
                ..offer()
            },
            "bedrooms",
        ),
        (
            PropertyOffer {
                bedrooms: None,
                ..offer()
            },
            "bedrooms not said",
        ),
        (
            PropertyOffer {
                sale_price_cents: Some(99),
                ..offer()
            },
            "below",
        ),
        (
            PropertyOffer {
                sale_price_cents: Some(201),
                ..offer()
            },
            "above",
        ),
        (
            PropertyOffer {
                sale_price_cents: None,
                ..offer()
            },
            "price not said",
        ),
    ] {
        assert!(!suits(refused).await, "{reason}");
    }

    let only_purpose = PropertySearch {
        purpose: Some(SearchPurpose::Sale),
        ..Default::default()
    };
    for (version, search) in [(1, only_purpose), (2, PropertySearch::default())] {
        save(&repository, &ana, &eva, search, Some(version))
            .await
            .unwrap();
        assert!(!suits(offer()).await, "nothing filled matches nothing");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_broker_neither_lists_counts_nor_opens_the_search_of_a_colleague(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    let account = ana.workspace_id();
    let [bia, caio] = [broker(account), broker(account)];
    let [of_bia, of_caio, removed, left] = [
        insert_contact(&pool, account, "Da Bia").await,
        insert_contact(&pool, account, "Do Caio").await,
        insert_contact(&pool, account, "Removido").await,
        insert_contact(&pool, account, "Saiu").await,
    ];
    let foreign = actor(Uuid::now_v7(), &[]);
    let elsewhere = insert_contact(&pool, foreign.workspace_id(), "De outra conta").await;
    for contact in [&of_bia, &of_caio, &removed, &left] {
        save(&repository, &ana, contact, whole(), None)
            .await
            .unwrap();
    }
    save(&repository, &foreign, &elsewhere, whole(), None)
        .await
        .unwrap();
    give(&pool, &of_bia, &bia).await;
    give(&pool, &of_caio, &caio).await;
    give(&pool, &left, &bia).await;
    for (sql, contact) in [
        (
            "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
            &removed,
        ),
        (
            "UPDATE customers.contacts SET transferred_at = now() WHERE id = $1",
            &left,
        ),
    ] {
        let changed = sqlx::query(sql).bind(contact.id()).execute(&pool);
        assert_eq!(changed.await.unwrap().rows_affected(), 1);
    }

    for (who, expected) in [
        (&ana, vec!["Da Bia", "Do Caio"]),
        (&bia, vec!["Da Bia"]),
        (&caio, vec!["Do Caio"]),
        (&foreign, vec!["De outra conta"]),
    ] {
        let (found, total) = names(&repository, who, &offer()).await;
        assert_eq!(
            (found, total),
            (
                expected.iter().map(|name| name.to_string()).collect(),
                expected.len() as u64
            )
        );
    }
    for hidden in [&of_bia, &removed, &left, &elsewhere] {
        let read = repository.find((&caio).into(), hidden.id()).await;
        assert_eq!(read.unwrap_err().status(), 404);
        let written = save(
            &repository,
            &caio,
            hidden,
            PropertySearch::default(),
            Some(1),
        )
        .await;
        assert_eq!(written.unwrap_err().status(), 404);
    }
}

/// 10,000 customers in 100 cities, one in 100 without a city.
#[sqlx::test(migrations = "./migrations")]
async fn who_looks_for_a_property_is_found_by_the_index_among_10_000(pool: PgPool) {
    let repository = repository(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    for sql in [
        "INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, \
         first_contact_on, legal_basis, version, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, 'person', 'Cliente ' || n, '', '{}', current_date, 'consent', 1, now(), now() \
         FROM generate_series(0, 9999) n",
        "INSERT INTO customers.property_searches (workspace_id, contact_id, purpose, state, city, districts, \
         categories, bedrooms_from, price_to_cents, recorded_by_user_id, updated_at) \
         SELECT $1, id, 'sale', place.state, place.city, '{}', '{house}', 1 + n % 4, 50000000 + n, $1, now() \
         FROM (SELECT id, split_part(name, ' ', 2)::int AS n FROM customers.contacts WHERE workspace_id = $1) one \
         CROSS JOIN LATERAL (SELECT CASE WHEN n / 100 % 100 > 0 THEN 'GO' END AS state, \
         CASE WHEN n / 100 % 100 > 0 THEN 'Cidade ' || n % 100 END AS city) place",
    ] {
        let filled = sqlx::query(sql).bind(ana.workspace_id()).execute(&pool);
        assert_eq!(filled.await.unwrap().rows_affected(), 10_000);
    }
    sqlx::raw_sql("ANALYZE customers.contacts; ANALYZE customers.property_searches")
        .execute(&pool)
        .await
        .unwrap();
    let offer = PropertyOffer {
        city: "cidade 7".into(),
        sale_price_cents: Some(50_000_000),
        bedrooms: Some(4),
        ..offer()
    };

    let started = Instant::now();
    let (_, total) = names(&repository, &ana, &offer).await;
    let took = started.elapsed();
    assert_eq!(
        total,
        99 + 100,
        "the ones of the city and the ones without one"
    );
    assert!(took < Duration::from_secs(1), "{took:?}");

    let explained = format!("EXPLAIN SELECT count(*) {}", searching());
    let plan: Vec<String> = bind_offer!(
        sqlx::query_scalar(AssertSqlSafe(explained)),
        Scope::from(&ana),
        &offer
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let plan = plan.join("\n");
    assert!(plan.contains("property_searches_city_idx"), "{plan}");
}
