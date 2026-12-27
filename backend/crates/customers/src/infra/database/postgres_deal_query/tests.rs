use shared_kernel::clock;
use sqlx::PgPool;
use time::Duration;

use super::*;
use crate::application::ports::fakes::InMemoryPropertyDirectory;
use crate::application::repositories::traits::{DealEdit, DealRepository, StageRepository};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, Deal, DealData, Property};
use crate::enterprise::value_objects::LeadSource;
use crate::infra::database::{PostgresDealRepository, PostgresStageRepository};
use crate::test_support::{actor, broker, encryption, insert_contact, insert_deal, no_properties};

async fn run(pool: &PgPool, sql: &str, workspace_id: Uuid, id: Uuid) {
    sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
        .bind(workspace_id)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

async fn change(pool: &PgPool, deal: &Deal, data: DealData) -> Deal {
    let after = deal.updated(data).unwrap();
    let writer = actor(deal.workspace_id(), &[]);
    let event = crate::application::audit::deal_event(
        &writer,
        shared_kernel::AuditAction::Updated,
        Some(deal),
        &after,
    )
    .unwrap();
    PostgresDealRepository::new(
        pool.clone(),
        encryption(),
        Arc::new(InMemoryPropertyDirectory::default()),
        no_properties(),
    )
    .update(
        Scope::everything_in(deal.workspace_id()),
        DealEdit {
            receivers: &[],
            before: deal,
            after: &after,
            linked: None,
            event: &event,
        },
        writer.user_id(),
    )
    .await
    .unwrap();
    after
}

async fn list(pool: &PgPool, workspace_id: Uuid, filter: DealFilter, sort: DealSort) -> Vec<Uuid> {
    let (cards, totals) = PostgresDealQuery::new(
        pool.clone(),
        no_properties(),
        Arc::new(InMemoryPropertyDirectory::default()),
    )
    .list(
        Scope::everything_in(workspace_id),
        &filter,
        sort,
        PageRequest::default(),
    )
    .await
    .unwrap();
    assert_eq!(totals.total, cards.len() as u64);
    cards.iter().map(|card| card.id).collect()
}

struct Scene {
    workspace_id: Uuid,
    people: [Contact; 3],
    deals: [Deal; 3],
    ana: Uuid,
}

async fn scene(pool: &PgPool) -> Scene {
    shared_kernel::migrate(pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    let mut people = Vec::new();
    for name in ["Ana Inventada", "Bia Inventada", "João 100% Inventado"] {
        people.push(insert_contact(pool, workspace_id, name).await);
    }
    let people: [Contact; 3] = people.try_into().unwrap();
    let first = insert_deal(pool, &[&people[0], &people[1]]).await;
    let second = insert_deal(pool, &[&people[1]]).await;
    let third = insert_deal(pool, &[&people[2]]).await;
    let ana = Uuid::now_v7();
    let first = change(
        pool,
        &first,
        DealData {
            property: Property {
                title: Some("Casa no Jardim América".into()),
                ..Property::default()
            },
            value_cents: Some(200),
            assignees: vec![ana],
            ..first.data().clone()
        },
    )
    .await;
    let second = change(
        pool,
        &second,
        DealData {
            property: Property {
                development: Some("Residencial_Um".into()),
                ..Property::default()
            },
            value_cents: Some(100),
            due_on: Some(clock::business_date(clock::now())),
            ..second.data().clone()
        },
    )
    .await;
    Scene {
        workspace_id,
        people,
        deals: [first, second, third],
        ana,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn each_filter_finds_its_deals_and_nothing_of_another_workspace(pool: PgPool) {
    let scene = scene(&pool).await;
    let [first, second, third] = [0, 1, 2].map(|index: usize| scene.deals[index].id());
    let label_id = Uuid::now_v7();
    run(
        &pool,
        "INSERT INTO customers.labels (id, workspace_id, name, color, created_at, updated_at) \
         VALUES ($2, $1, 'Quente', 'red', now(), now())",
        scene.workspace_id,
        label_id,
    )
    .await;
    run(
        &pool,
        "INSERT INTO customers.deal_labels (workspace_id, deal_id, label_id) \
         SELECT workspace_id, $2, id FROM customers.labels WHERE workspace_id = $1",
        scene.workspace_id,
        second,
    )
    .await;
    for (deal, source) in [(0, "'ad'"), (1, "NULL")] {
        run(
            &pool,
            &format!(
                "INSERT INTO customers.leads (id, workspace_id, contact_id, deal_id, intent, source, \
                 received_at, created_at, updated_at) SELECT gen_random_uuid(), $1, contact_id, $2, 'buy', \
                 {source}, now(), now(), now() FROM customers.deal_parties WHERE deal_id = $2 AND position = 1"
            ),
            scene.workspace_id,
            scene.deals[deal].id(),
        )
        .await;
    }
    let text = |value: &str| Some(value.to_string());
    let base = DealFilter::default;
    let cases = [
        (base(), vec![first, second, third]),
        (
            DealFilter {
                assignee: Some(AssigneeFilter::User(scene.ana)),
                ..base()
            },
            vec![first],
        ),
        (
            DealFilter {
                assignee: Some(AssigneeFilter::NobodyOf(vec![scene.ana])),
                ..base()
            },
            vec![second, third],
        ),
        (
            DealFilter {
                assignee: Some(AssigneeFilter::NobodyOf(vec![Uuid::now_v7()])),
                ..base()
            },
            vec![first, second, third],
        ),
        (
            DealFilter {
                assignee: Some(AssigneeFilter::NoMatch),
                ..base()
            },
            vec![],
        ),
        (
            DealFilter {
                label_id: Some(label_id),
                ..base()
            },
            vec![second],
        ),
        (
            DealFilter {
                source: Some(SourceFilter::Is(LeadSource::Ad)),
                ..base()
            },
            vec![first],
        ),
        (
            DealFilter {
                source: Some(SourceFilter::NotInformed),
                ..base()
            },
            vec![second, third],
        ),
        (
            DealFilter {
                property: text("JARDIM  america"),
                ..base()
            },
            vec![first],
        ),
        (
            DealFilter {
                property: text("l_u"),
                ..base()
            },
            vec![second],
        ),
        (
            DealFilter {
                customer: text("bia"),
                ..base()
            },
            vec![first, second],
        ),
        (
            DealFilter {
                customer: text("joao 100%"),
                ..base()
            },
            vec![third],
        ),
        (
            DealFilter {
                contact_id: Some(scene.people[0].id()),
                ..base()
            },
            vec![first],
        ),
        (
            DealFilter {
                stage_id: Some(Uuid::now_v7()),
                ..base()
            },
            vec![],
        ),
    ];
    let other = Uuid::now_v7();
    for (index, (filter, expected)) in cases.into_iter().enumerate() {
        let foreign = list(&pool, other, filter.clone(), DealSort::Board).await;
        assert!(foreign.is_empty(), "case {index}");
        let board = PostgresDealQuery::new(
            pool.clone(),
            no_properties(),
            Arc::new(InMemoryPropertyDirectory::default()),
        )
        .board(Scope::everything_in(scene.workspace_id), &filter, 30)
        .await
        .unwrap();
        let on_board: Vec<Uuid> = board
            .iter()
            .flat_map(|page| page.cards.iter().map(|card| card.id))
            .collect();
        assert_eq!(on_board, expected, "case {index}");
        let found = list(&pool, scene.workspace_id, filter, DealSort::Board).await;
        assert_eq!(found, expected, "case {index}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_list_sorts_with_empty_values_last(pool: PgPool) {
    let scene = scene(&pool).await;
    let [first, second, third] = [0, 1, 2].map(|index: usize| scene.deals[index].id());
    for (sort, expected) in [
        (DealSort::LastChange, [second, first, third]),
        (DealSort::HighestValue, [first, second, third]),
        (DealSort::LowestValue, [second, first, third]),
        (DealSort::DueDate, [second, first, third]),
        (DealSort::Board, [first, second, third]),
        (DealSort::LongestStopped, [first, second, third]),
    ] {
        let found = list(&pool, scene.workspace_id, DealFilter::default(), sort).await;
        assert_eq!(found, expected, "{sort:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_list_of_a_customer_says_their_role_in_each_deal(pool: PgPool) {
    let scene = scene(&pool).await;
    let [first, second] = [0, 1].map(|index: usize| scene.deals[index].id());
    let bia = scene.people[1].id();
    let sells = sqlx::query(
        "UPDATE customers.deal_parties SET role = 'seller' WHERE deal_id = $1 AND contact_id = $2",
    )
    .bind(first)
    .bind(bia)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(sells.rows_affected(), 1);
    // The list reads one role of each deal.
    let twice = sqlx::query(
        "INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
         VALUES ($1, $2, $3, 'buyer', 9)",
    )
    .bind(scene.workspace_id)
    .bind(first)
    .bind(bia)
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(twice.as_database_error().unwrap().is_unique_violation());

    let query = PostgresDealQuery::new(
        pool.clone(),
        no_properties(),
        Arc::new(InMemoryPropertyDirectory::default()),
    );
    let scope = Scope::everything_in(scene.workspace_id);
    let roles = async |contact_id: Option<Uuid>| {
        let filter = DealFilter {
            contact_id,
            ..DealFilter::default()
        };
        let page = PageRequest::default();
        let (cards, totals) = query
            .list(scope, &filter, DealSort::Board, page)
            .await
            .unwrap();
        assert_eq!(totals.total, cards.len() as u64);
        cards
            .iter()
            .map(|card| (card.id, card.contact_role))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        roles(Some(bia)).await,
        [
            (first, Some(PartyRole::Seller)),
            (second, Some(PartyRole::Buyer))
        ]
    );
    let every_deal = roles(None).await;
    assert_eq!(every_deal.len(), 3);
    assert!(every_deal.iter().all(|(_, role)| role.is_none()));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_open_ones_come_first_and_every_page_counts_them_all(pool: PgPool) {
    let scene = scene(&pool).await;
    let [first, second, third] = [0, 1, 2].map(|index: usize| scene.deals[index].id());
    for (sql, id) in [
        (
            "UPDATE customers.deals SET loss_reason = 'price' WHERE id = $1",
            second,
        ),
        (
            "UPDATE customers.deals SET closing_id = gen_random_uuid(), closed_on = current_date WHERE id = $1",
            first,
        ),
    ] {
        let ended = sqlx::query(sql).bind(id).execute(&pool).await.unwrap();
        assert_eq!(ended.rows_affected(), 1);
    }
    let query = PostgresDealQuery::new(
        pool.clone(),
        no_properties(),
        Arc::new(InMemoryPropertyDirectory::default()),
    );
    for (page, expected) in [(1, third), (2, second), (3, first)] {
        let (cards, totals) = query
            .list(
                Scope::everything_in(scene.workspace_id),
                &DealFilter::default(),
                DealSort::OpenFirst,
                PageRequest::new(Some(page), Some(1)).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cards[0].id, expected, "page {page}");
        assert_eq!((totals.total, totals.open, totals.closed), (3, 1, 1));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn only_activities_stage_changes_and_done_follow_ups_keep_a_deal_moving(pool: PgPool) {
    let scene = scene(&pool).await;
    let deal = &scene.deals[0];
    let week_ago = clock::now() - Duration::days(7);
    for table in ["deals SET created_at", "activities SET occurred_at"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE customers.{table} = now() - interval '10 days'"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    let stopped = async || {
        let filter = DealFilter {
            stopped_since: Some(week_ago),
            contact_id: Some(scene.people[0].id()),
            ..DealFilter::default()
        };
        !list(&pool, scene.workspace_id, filter, DealSort::LongestStopped)
            .await
            .is_empty()
    };
    let insert = |kind: &str| {
        format!(
            "INSERT INTO customers.activities (id, workspace_id, deal_id, kind, occurred_at, created_at, updated_at) \
             VALUES (gen_random_uuid(), $1, $2, '{kind}', now(), now(), now())"
        )
    };
    assert!(stopped().await);
    for (kind, moves) in [
        ("value_changed", false),
        ("assignee_added", false),
        ("party_added", false),
        ("note", true),
        ("stage_changed", true),
        ("deal_reopened", true),
    ] {
        run(&pool, &insert(kind), scene.workspace_id, deal.id()).await;
        assert_eq!(stopped().await, !moves, "{kind}");
        run(
            &pool,
            "DELETE FROM customers.activities WHERE workspace_id = $1 AND deal_id = $2",
            scene.workspace_id,
            deal.id(),
        )
        .await;
    }
    let follow_up = |completed: &str| {
        format!(
            "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, deal_id, assignee_id, action, \
             due_on, completed_at, created_at, updated_at) SELECT gen_random_uuid(), $1, contact_id, $2, \
             gen_random_uuid(), 'Ligar', current_date, {completed}, now(), now() \
             FROM customers.deal_parties WHERE deal_id = $2 AND position = 1"
        )
    };
    run(&pool, &follow_up("NULL"), scene.workspace_id, deal.id()).await;
    assert!(stopped().await);
    run(&pool, &follow_up("now()"), scene.workspace_id, deal.id()).await;
    assert!(!stopped().await);

    let stages = PostgresStageRepository::new(pool.clone(), false);
    let lost = stages.list(scene.workspace_id).await.unwrap()[6].id();
    run(
        &pool,
        "DELETE FROM customers.follow_ups WHERE workspace_id = $1 AND deal_id = $2",
        scene.workspace_id,
        deal.id(),
    )
    .await;
    assert!(stopped().await);
    run(
        &pool,
        "UPDATE customers.deals SET stage_id = $2 WHERE workspace_id = $1",
        scene.workspace_id,
        lost,
    )
    .await;
    assert!(!stopped().await);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_card_joins_labels_next_action_checklist_and_the_main_customer(pool: PgPool) {
    let scene = scene(&pool).await;
    let deal = &scene.deals[0];
    for sql in [
        "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, deal_id, assignee_id, action, \
         due_on, due_time, completed_at, deleted_at, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, p.contact_id, $2, gen_random_uuid(), v.action, v.due_on, v.due_time, \
         v.completed_at, v.deleted_at, now(), now() FROM customers.deal_parties p, (VALUES \
         ('Feita', date '2026-01-01', NULL::time, now(), NULL::timestamptz), \
         ('Removida', date '2026-01-01', NULL, NULL, now()), \
         ('Sem hora', date '2026-02-01', NULL, NULL, NULL), \
         ('Primeira', date '2026-02-01', time '09:30', NULL, NULL), \
         ('Depois', date '2026-03-01', NULL, NULL, NULL)) \
         AS v (action, due_on, due_time, completed_at, deleted_at) \
         WHERE p.deal_id = $2 AND p.position = 1",
        "INSERT INTO customers.deal_checklist_items (id, workspace_id, deal_id, text, done, position, \
         created_at, updated_at, deleted_at) SELECT gen_random_uuid(), $1, $2, 'Item', n <= 3, n, now(), now(), \
         CASE WHEN n = 8 THEN now() END FROM generate_series(1, 8) AS n",
        "WITH label AS (INSERT INTO customers.labels (id, workspace_id, name, color, created_at, updated_at, \
         deleted_at) SELECT gen_random_uuid(), $1, name, 'red', now(), now(), removed FROM (VALUES \
         ('Ágil', NULL::timestamptz), ('Zelo', NULL), ('Fora', now())) AS v (name, removed) RETURNING id) \
         SELECT id FROM label WHERE $2::uuid IS NOT NULL",
        "INSERT INTO customers.deal_labels (workspace_id, deal_id, label_id) \
         SELECT workspace_id, $2, id FROM customers.labels WHERE workspace_id = $1",
    ] {
        run(&pool, sql, scene.workspace_id, deal.id()).await;
    }

    let query = PostgresDealQuery::new(
        pool.clone(),
        no_properties(),
        Arc::new(InMemoryPropertyDirectory::default()),
    );
    let detail = query
        .detail(Scope::everything_in(scene.workspace_id), deal.id())
        .await
        .unwrap()
        .unwrap();

    let card = detail.card;
    assert_eq!(card.customer_name, "Ana Inventada");
    assert_eq!(card.contact_id, scene.people[0].id());
    assert_eq!((card.checklist_done, card.checklist_total), (3, 7));
    let labels: Vec<&str> = card
        .labels
        .iter()
        .map(|label| label.name.as_str())
        .collect();
    assert_eq!(labels, ["Ágil", "Zelo"]);
    assert_eq!(card.next_action.unwrap().action, "Primeira");
    assert_eq!(card.assignees, [scene.ana]);
    assert!(detail.deal == *deal);
    let names: Vec<&str> = detail
        .parties
        .iter()
        .map(|party| party.name.as_str())
        .collect();
    assert_eq!(names, ["Ana Inventada", "Bia Inventada"]);
    assert!(
        query
            .detail(Scope::everything_in(Uuid::now_v7()), deal.id())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn each_column_brings_thirty_cards_and_its_whole_count(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let mut deals = Vec::new();
    for _ in 0..32 {
        deals.push(insert_deal(&pool, &[&ana]).await.id());
    }
    let query = PostgresDealQuery::new(
        pool.clone(),
        no_properties(),
        Arc::new(InMemoryPropertyDirectory::default()),
    );
    let filter = DealFilter::default();

    let board = query
        .board(Scope::everything_in(workspace_id), &filter, 30)
        .await
        .unwrap();
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].total, 32);
    let shown: Vec<Uuid> = board[0].cards.iter().map(|card| card.id).collect();
    assert_eq!(shown, deals[..30]);

    let page = PageRequest::new(Some(2), Some(30)).unwrap();
    let in_novo = DealFilter {
        stage_id: Some(board[0].stage_id),
        ..DealFilter::default()
    };
    let (rest, totals) = query
        .list(
            Scope::everything_in(workspace_id),
            &in_novo,
            DealSort::Board,
            page,
        )
        .await
        .unwrap();
    let rest: Vec<Uuid> = rest.iter().map(|card| card.id).collect();
    assert_eq!((rest.as_slice(), totals.total), (&deals[30..], 32));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_first_page_of_board_and_list_answers_fast_with_two_thousand_deals(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    let who = broker(workspace_id);
    let stages = PostgresStageRepository::new(pool.clone(), false)
        .list(workspace_id)
        .await
        .unwrap();
    let open: Vec<Uuid> = stages[..5].iter().map(|stage| stage.id()).collect();
    for statement in [
        "INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, \
         first_contact_on, legal_basis, version, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, 'person', 'Pessoa Inventada ' || n, '+55629' || lpad(n::text, 8, '0'), \
         '{}', current_date, 'pre_contract', 1, now(), now() FROM generate_series(1, 5000) n",
        "INSERT INTO customers.deals (id, workspace_id, stage_id, position, property_title, value_cents, \
         version, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, ($2::uuid[])[1 + n % 5], n, 'Casa Inventada ' || n, n * 1000, 1, \
         now() - make_interval(days => n % 30), now() - make_interval(days => n % 30) \
         FROM generate_series(1, 2000) n",
        "INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
         SELECT $1, d.id, c.id, 'buyer', 1 FROM \
         (SELECT id, row_number() OVER (ORDER BY id) r FROM customers.deals WHERE workspace_id = $1) d \
         JOIN (SELECT id, row_number() OVER (ORDER BY id) r FROM customers.contacts WHERE workspace_id = $1) c \
         ON c.r = d.r",
        "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
         SELECT $1, id, gen_random_uuid(), 1 FROM customers.deals WHERE workspace_id = $1",
        "INSERT INTO customers.activities (id, workspace_id, deal_id, kind, occurred_at, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, id, 'deal_created', now(), now(), now() FROM customers.deals \
         WHERE workspace_id = $1",
        "UPDATE customers.deal_assignees SET user_id = $3 WHERE ('x' || right(deal_id::text, 1))::bit(4)::int < 4 AND workspace_id = $1",
        "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = $4 WHERE workspace_id = $1 \
         AND id IN (SELECT contact_id FROM customers.deal_parties JOIN customers.deal_assignees USING (workspace_id, deal_id) WHERE user_id = $3)",
        "ANALYZE",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement.to_string()))
            .bind(workspace_id)
            .bind(&open)
            .bind(who.user_id())
            .bind(who.agency_member_id())
            .execute(&pool)
            .await
            .unwrap();
    }
    let query = PostgresDealQuery::new(
        pool.clone(),
        no_properties(),
        Arc::new(InMemoryPropertyDirectory::default()),
    );
    let customer = DealFilter {
        customer: Some("inventada 19".into()),
        ..DealFilter::default()
    };
    query
        .board(
            Scope::everything_in(workspace_id),
            &DealFilter::default(),
            30,
        )
        .await
        .unwrap();

    for scope in [Scope::everything_in(workspace_id), Scope::from(&who)] {
        let mut fastest = [std::time::Duration::MAX; 3];
        let mut totals = [0; 2];
        for _ in 0..3 {
            let started = std::time::Instant::now();
            let board = query
                .board(scope, &DealFilter::default(), 30)
                .await
                .unwrap();
            fastest[0] = fastest[0].min(started.elapsed());
            let started = std::time::Instant::now();
            let (_, listed) = query
                .list(
                    scope,
                    &DealFilter::default(),
                    DealSort::LastChange,
                    PageRequest::default(),
                )
                .await
                .unwrap();
            fastest[1] = fastest[1].min(started.elapsed());
            let started = std::time::Instant::now();
            query
                .list(
                    scope,
                    &customer,
                    DealSort::LastChange,
                    PageRequest::default(),
                )
                .await
                .unwrap();
            fastest[2] = fastest[2].min(started.elapsed());
            totals = [
                board.iter().map(|page| page.total).sum::<u64>(),
                listed.total,
            ];
        }

        let [board, list, search] = fastest;
        println!(
            "{totals:?} fastest of 3: board {board:?} list {list:?} customer search {search:?}"
        );
        assert_eq!(totals[0], totals[1]);
        match scope.only_user() {
            None => assert_eq!(totals[0], 2000),
            Some(_) => assert!((200..1000).contains(&totals[0]), "{totals:?}"),
        }
        for took in fastest {
            assert!(took < std::time::Duration::from_millis(300), "{took:?}");
        }
    }
}
