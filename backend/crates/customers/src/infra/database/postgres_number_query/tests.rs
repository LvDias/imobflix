use std::sync::Arc;

use shared_kernel::{Actor, Channel, PageRequest, clock};
use sqlx::PgPool;
use time::Date;
use time::macros::date;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::InMemoryPropertyDirectory;
use crate::application::queries::{DealQuery, DealSort, DealTotals};
use crate::application::repositories::traits::{ContactFilter, ContactRepository};
use crate::application::usecases::dashboard::CustomerNumbersUseCase;
use crate::enterprise::entities::Contact;
use crate::infra::database::{PostgresContactRepository, PostgresDealQuery, stages};
use crate::test_support::{actor, broker, encryption, insert_contact, insert_deal, no_properties};

const YEAR: (Date, Date) = (date!(2026 - 01 - 01), date!(2026 - 12 - 31));

fn period((from, to): (Date, Date)) -> Period {
    Period::new(from, to).unwrap()
}

struct Scene {
    pool: PgPool,
    stages: Vec<Uuid>,
    owner: Actor,
    ana: Actor,
    caio: Actor,
    stranger: Actor,
}

#[derive(Clone, Copy)]
enum Ending {
    Open(usize),
    Closed(Date),
    Lost(&'static str, Option<Date>),
}

impl Scene {
    async fn new(pool: PgPool) -> Self {
        shared_kernel::migrate(&pool).await.unwrap();
        let workspace_id = Uuid::now_v7();
        let owner = actor(workspace_id, &["customer:read"]);
        // Reading them for the first time makes them.
        let mut tx = pool.begin().await.unwrap();
        let stages = stages::list(&mut tx, workspace_id, false).await.unwrap();
        tx.commit().await.unwrap();
        let stages = stages.iter().map(|stage| stage.id()).collect();
        Self {
            pool,
            stages,
            ana: broker(workspace_id),
            caio: broker(workspace_id),
            stranger: actor(Uuid::now_v7(), &["customer:read"]),
            owner,
        }
    }

    async fn contact(&self, of: &Actor, source: Option<&str>, on: Date) -> Contact {
        let workspace_id = of.workspace_id();
        let contact = insert_contact(&self.pool, workspace_id, "Cliente Inventado").await;
        let owner = of.agency_member_id();
        sqlx::query(
            "UPDATE customers.contacts SET source = $2, first_contact_on = $3, owner_member_id = $4, \
             ownership = CASE WHEN $4::uuid IS NULL THEN 'agency' ELSE 'broker' END WHERE id = $1",
        )
        .bind(contact.id())
        .bind(source)
        .bind(on)
        .bind(owner)
        .execute(&self.pool)
        .await
        .unwrap();
        contact
    }

    async fn deal(&self, of: &Actor, value_cents: Option<i64>, ending: Ending) -> Uuid {
        let contact = insert_contact(&self.pool, of.workspace_id(), "Comprador Inventado").await;
        let id = insert_deal(&self.pool, &[&contact]).await.id();
        let (stage, closed_on, reason, lost_on) = match ending {
            Ending::Open(stage) => (Some(self.stages[stage]), None, None, None),
            Ending::Closed(on) => (None, Some(on), None, None),
            Ending::Lost(reason, on) => (None, None, Some(reason), on),
        };
        let kind = match ending {
            Ending::Closed(_) => "closed",
            _ => "lost",
        };
        sqlx::query(
            "UPDATE customers.deals d SET value_cents = $2, closed_on = $4, \
             closing_id = CASE WHEN $4::date IS NOT NULL THEN d.id END, loss_reason = $5, lost_on = $6, \
             stage_id = coalesce($3, (SELECT s.id FROM customers.stages s \
              WHERE s.workspace_id = d.workspace_id AND s.kind = $7)), \
             position = (SELECT coalesce(max(position), 0) + 1 FROM customers.deals) WHERE d.id = $1",
        )
        .bind(id)
        .bind(value_cents)
        .bind(stage)
        .bind(closed_on)
        .bind(reason)
        .bind(lost_on)
        .bind(kind)
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query("DELETE FROM customers.deal_assignees WHERE deal_id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
             VALUES ($1, $2, $3, 0)",
        )
        .bind(of.workspace_id())
        .bind(id)
        .bind(of.user_id())
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn set(&self, table: &str, column: &str, id: Uuid) {
        let sql = format!("UPDATE customers.{table} SET {column} = now() WHERE id = $1");
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn numbers(&self, who: &Actor, measure: Measure) -> Numbers {
        CustomerNumbersUseCase::new(Arc::new(PostgresNumberQuery::new(self.pool.clone())))
            .handle(who, measure)
            .await
            .unwrap()
    }

    /// Each group with something in it, as (key, count, value, without value).
    async fn found(&self, who: &Actor, measure: Measure) -> Vec<(String, u64, i64, u64)> {
        let groups = self.numbers(who, measure).await.groups.into_iter();
        groups
            .filter(|group| group.total != Total::default())
            .map(|Group { key, total, .. }| {
                (key, total.count, total.value_cents, total.without_value)
            })
            .collect()
    }

    async fn count(&self, who: &Actor, measure: Measure) -> u64 {
        let numbers = self.numbers(who, measure).await;
        numbers.groups.iter().map(|group| group.total.count).sum()
    }

    async fn deals_of_the_list(&self, who: &Actor, stage_id: Option<Uuid>) -> (DealTotals, i64) {
        let filter = DealFilter {
            stage_id,
            ..DealFilter::default()
        };
        let page = PageRequest::new(None, Some(100)).unwrap();
        let (cards, totals) = PostgresDealQuery::new(
            self.pool.clone(),
            no_properties(),
            Arc::new(InMemoryPropertyDirectory::default()),
        )
        .list(who.into(), &filter, DealSort::Board, page)
        .await
        .unwrap();
        assert_eq!(totals.total, cards.len() as u64, "all in one page");
        (
            totals,
            cards.iter().filter_map(|card| card.value_cents).sum(),
        )
    }

    async fn contacts_of_the_list(&self, who: &Actor) -> u64 {
        PostgresContactRepository::new(self.pool.clone(), encryption(), no_properties())
            .list(
                who.into(),
                &ContactFilter::default(),
                PageRequest::default(),
            )
            .await
            .unwrap()
            .1
    }
}

fn row(key: &str, count: u64, value_cents: i64, without_value: u64) -> (String, u64, i64, u64) {
    (key.into(), count, value_cents, without_value)
}

#[sqlx::test(migrations = "./migrations")]
async fn the_deals_of_the_numbers_are_the_ones_of_the_list(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene {
        owner,
        ana,
        caio,
        stranger,
        ..
    } = &scene;
    let december = date!(2026 - 12 - 31);
    for (of, value, ending) in [
        (ana, Some(100), Ending::Open(0)),
        (ana, None, Ending::Open(0)),
        (caio, Some(1_000), Ending::Open(0)),
        (caio, Some(2_000), Ending::Open(1)),
        (ana, Some(10_000), Ending::Closed(date!(2026 - 01 - 01))),
        (caio, Some(20_000), Ending::Closed(december)),
        (caio, None, Ending::Closed(december)),
        (caio, Some(40_000), Ending::Closed(date!(2025 - 12 - 31))),
        (caio, Some(80_000), Ending::Closed(date!(2027 - 01 - 01))),
        (ana, Some(3), Ending::Lost("price", Some(december))),
        (
            caio,
            Some(5),
            Ending::Lost("price", Some(date!(2026 - 03 - 10))),
        ),
        (
            caio,
            Some(7),
            Ending::Lost("gave_up", Some(date!(2025 - 03 - 10))),
        ),
        (caio, Some(11), Ending::Lost("other", None)),
    ] {
        scene.deal(of, value, ending).await;
    }
    // Neither is in the list.
    for column in ["deleted_at", "transferred_at"] {
        for ending in [
            Ending::Open(0),
            Ending::Closed(december),
            Ending::Lost("price", Some(december)),
            Ending::Lost("price", None),
        ] {
            let id = scene.deal(ana, Some(1_000_000), ending).await;
            scene.set("deals", column, id).await;
        }
    }

    let [first, second] = [0, 1].map(|index| scene.stages[index].to_string());
    let open = Measure::OpenDealsByStage;
    let closed = Measure::ClosedDealsByMonth(period(YEAR));
    let lost = Measure::LostDealsByMonth(period(YEAR));
    let reasons = Measure::LostDealsByReason(None);
    assert_eq!(
        scene.found(owner, open).await,
        [row(&first, 3, 1_100, 1), row(&second, 1, 2_000, 0)]
    );
    assert_eq!(scene.found(ana, open).await, [row(&first, 2, 100, 1)]);
    assert_eq!(
        scene.found(caio, open).await,
        [row(&first, 1, 1_000, 0), row(&second, 1, 2_000, 0)]
    );
    assert_eq!(
        scene.found(owner, closed).await,
        [row("2026-01", 1, 10_000, 0), row("2026-12", 2, 20_000, 1)]
    );
    assert_eq!(
        scene.found(ana, closed).await,
        [row("2026-01", 1, 10_000, 0)]
    );
    assert_eq!(
        scene.found(owner, lost).await,
        [row("2026-03", 1, 5, 0), row("2026-12", 1, 3, 0)]
    );
    assert_eq!(
        scene.found(owner, reasons).await,
        [
            row("price", 2, 8, 0),
            row("gave_up", 1, 7, 0),
            row("other", 1, 11, 0)
        ]
    );
    assert_eq!(scene.found(ana, reasons).await, [row("price", 1, 3, 0)]);

    let in_the_year = Measure::LostDealsByReason(Some(period(YEAR)));
    assert_eq!(
        scene.found(owner, in_the_year).await,
        [row("price", 2, 8, 0)]
    );
    let undated = Total {
        count: 1,
        value_cents: 11,
        without_value: 0,
    };
    for (who, measure, expected) in [
        (owner, lost, undated),
        (owner, in_the_year, undated),
        (caio, in_the_year, undated),
        (ana, in_the_year, Total::default()),
        (owner, reasons, Total::default()),
        (owner, closed, Total::default()),
        (owner, open, Total::default()),
    ] {
        assert_eq!(
            scene.numbers(who, measure).await.undated,
            expected,
            "{measure:?}"
        );
    }

    // Of what each person sees, also before the period.
    for (who, measure, first) in [
        (owner, closed, Some("2025-12")),
        (ana, closed, Some("2026-01")),
        (owner, lost, Some("2025-03")),
        (ana, lost, Some("2026-12")),
        (stranger, closed, None),
        (owner, reasons, None),
    ] {
        let numbers = scene.numbers(who, measure).await;
        assert_eq!(numbers.first_month.as_deref(), first, "{measure:?}");
    }

    let months = [2025, 2026, 2027].map(|year| {
        let of = |month, day| Date::from_calendar_date(year, month, day).unwrap();
        period((of(time::Month::January, 1), of(time::Month::December, 31)))
    });
    for who in [owner, ana, caio, stranger] {
        let (totals, _) = scene.deals_of_the_list(who, None).await;
        assert_eq!(scene.count(who, open).await, totals.open);
        let mut ended = 0;
        for year in months {
            ended += scene.count(who, Measure::ClosedDealsByMonth(year)).await;
        }
        assert_eq!(ended, totals.closed);
        let lost = totals.total - totals.open - totals.closed;
        assert_eq!(scene.count(who, reasons).await, lost);
        for group in scene.numbers(who, open).await.groups {
            let stage_id = Uuid::parse_str(&group.key).unwrap();
            let (totals, value) = scene.deals_of_the_list(who, Some(stage_id)).await;
            assert_eq!(
                (group.total.count, group.total.value_cents),
                (totals.open, value)
            );
        }
    }
    assert_eq!(scene.count(stranger, open).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_customers_of_the_numbers_are_the_ones_of_the_list(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene {
        owner,
        ana,
        caio,
        stranger,
        ..
    } = &scene;
    let from_ad = scene.contact(ana, Some("ad"), date!(2026 - 12 - 31)).await;
    scene.contact(ana, None, date!(2026 - 01 - 01)).await;
    scene.contact(caio, Some("ad"), date!(2026 - 12 - 01)).await;
    scene
        .contact(caio, Some("site"), date!(2025 - 12 - 31))
        .await;
    scene
        .contact(owner, Some("ad"), date!(2027 - 01 - 01))
        .await;
    scene
        .contact(stranger, Some("other"), date!(2026 - 12 - 31))
        .await;
    // Of the agency, and Ana only attends.
    let attended = scene
        .contact(owner, Some("organic"), date!(2026 - 06 - 15))
        .await;
    sqlx::query("UPDATE customers.contacts SET assignee_member_id = $2 WHERE id = $1")
        .bind(attended.id())
        .bind(ana.agency_member_id())
        .execute(&scene.pool)
        .await
        .unwrap();
    for column in ["deleted_at", "transferred_at"] {
        let gone = scene.contact(ana, Some("ad"), date!(2026 - 12 - 31)).await;
        scene.set("contacts", column, gone.id()).await;
    }
    // Came back by the site. The list finds them by both, and here they count once.
    let deal = insert_deal(&scene.pool, &[&from_ad]).await;
    sqlx::query(
        "INSERT INTO customers.leads (id, workspace_id, contact_id, deal_id, intent, source, received_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'buy', 'site', now(), now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(ana.workspace_id())
    .bind(from_ad.id())
    .bind(deal.id())
    .execute(&scene.pool)
    .await
    .unwrap();

    let sources = Measure::ContactsBySource(None);
    let of_the_year = Measure::ContactsBySource(Some(period(YEAR)));
    let months = Measure::ContactsByMonth(period(YEAR));
    assert_eq!(
        scene.found(owner, sources).await,
        [
            row("ad", 3, 0, 0),
            row("none", 1, 0, 0),
            row("organic", 1, 0, 0),
            row("site", 1, 0, 0)
        ]
    );
    assert_eq!(
        scene.found(owner, of_the_year).await,
        [
            row("ad", 2, 0, 0),
            row("none", 1, 0, 0),
            row("organic", 1, 0, 0)
        ]
    );
    assert_eq!(
        scene.found(owner, months).await,
        [
            row("2026-01", 1, 0, 0),
            row("2026-06", 1, 0, 0),
            row("2026-12", 2, 0, 0)
        ]
    );
    assert_eq!(
        scene.found(ana, sources).await,
        [
            row("ad", 1, 0, 0),
            row("none", 1, 0, 0),
            row("organic", 1, 0, 0)
        ]
    );
    assert_eq!(scene.found(caio, months).await, [row("2026-12", 1, 0, 0)]);
    for (who, first) in [(owner, "2025-12"), (ana, "2026-01"), (stranger, "2026-12")] {
        let numbers = scene.numbers(who, months).await;
        assert_eq!(numbers.first_month.as_deref(), Some(first));
    }
    assert_eq!(
        scene.found(stranger, months).await,
        [row("2026-12", 1, 0, 0)]
    );
    for who in [owner, ana, caio, stranger] {
        let listed = scene.contacts_of_the_list(who).await;
        assert_eq!(scene.count(who, sources).await, listed);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_empty_stage_or_month_comes_with_zero_and_in_order(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let stages = scene.numbers(&scene.owner, Measure::OpenDealsByStage).await;
    let keys: Vec<_> = stages
        .groups
        .iter()
        .map(|group| group.key.clone())
        .collect();
    let open: Vec<_> = scene.stages[..scene.stages.len() - 2]
        .iter()
        .map(Uuid::to_string)
        .collect();
    assert_eq!(keys, open, "without Fechado and Perdido");
    assert!(stages.groups.iter().all(|group| group.name.is_some()));

    let year = period(YEAR);
    for measure in [
        Measure::ClosedDealsByMonth(year),
        Measure::LostDealsByMonth(year),
        Measure::ContactsByMonth(year),
    ] {
        let numbers = scene.numbers(&scene.owner, measure).await;
        let keys: Vec<_> = numbers
            .groups
            .iter()
            .map(|group| group.key.clone())
            .collect();
        assert_eq!(keys, year.months(), "{measure:?}");
        assert!(
            numbers
                .groups
                .iter()
                .all(|group| group.total == Total::default())
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn without_the_permission_nothing_is_read_even_in_an_individual_account(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let year = period(YEAR);
    let workspace_id = scene.owner.workspace_id();
    // Both scopes would open: one has customer:read_all, and nobody is limited to the own customers here.
    let finance = actor(workspace_id, &["finance:access"]);
    let nothing = Actor::new(Uuid::now_v7(), workspace_id, Vec::new(), Channel::Web);
    let numbers = CustomerNumbersUseCase::new(Arc::new(PostgresNumberQuery::new(scene.pool)));
    for who in [&finance, &nothing] {
        for measure in [
            Measure::OpenDealsByStage,
            Measure::ClosedDealsByMonth(year),
            Measure::LostDealsByMonth(year),
            Measure::LostDealsByReason(None),
            Measure::ContactsBySource(None),
            Measure::ContactsByMonth(year),
        ] {
            let refused = numbers.handle(who, measure).await;
            assert!(
                matches!(refused, Err(UseCaseError::Forbidden)),
                "{measure:?}"
            );
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_customer_registered_today_is_in_this_month(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let today = clock::business_date(clock::now());
    insert_contact(&scene.pool, scene.owner.workspace_id(), "Bia Inventada").await;
    let measure = Measure::ContactsByMonth(period((today, today)));
    assert_eq!(scene.count(&scene.owner, measure).await, 1);
}
