use shared_kernel::clock;

use super::*;
use crate::application::audit::price_list_event;
use crate::application::repositories::traits::{
    PriceListRepository, PriceListWrite, StoredPriceList,
};
use crate::enterprise::entities::{
    Corrections, PlanPrice, PriceListContent, PriceListDays, PriceListState,
};

const MARCH: Date = date!(2027 - 03 - 01);

fn content(starts_on: Date, prices: &[(Uuid, i64)]) -> PriceListContent {
    let priced = |(id, price_cents): &(Uuid, i64)| {
        let price = PlanPrice {
            price_cents: *price_cents,
            down_payment_cents: Some(1),
            installment_cents: None,
        };
        (*id, price)
    };
    PriceListContent {
        days: PriceListDays {
            starts_on,
            ends_on: None,
        },
        prices: prices.iter().map(priced).collect(),
    }
}

/// One development and its price lists.
struct Lists {
    scene: Scene,
    repository: PostgresPriceListRepository,
    id: Uuid,
}

impl Lists {
    async fn new(scene: Scene) -> Self {
        Self {
            repository: PostgresPriceListRepository::new(scene.pool.clone()),
            id: scene.register(tower()).await.development.record().id,
            scene,
        }
    }

    fn ids(&self) -> (Uuid, Uuid) {
        (self.scene.workspace_id(), self.id)
    }

    async fn version(&self) -> i64 {
        let found = self.scene.find(self.id).await.unwrap();
        found.development.record().catalog_version
    }

    fn write(&self, price_list_id: Uuid, catalog_version: i64) -> PriceListWrite {
        let changes = AuditChanges::new();
        let ids = (self.id, price_list_id);
        PriceListWrite {
            workspace_id: self.scene.workspace_id(),
            development_id: self.id,
            price_list_id,
            catalog_version,
            member_id: self.scene.member_id,
            audit: price_list_event(&self.scene.ana, AuditAction::Updated, ids, changes).unwrap(),
        }
    }

    async fn save(&self, content: PriceListContent) -> Result<Uuid, UseCaseError> {
        let write = self.write(Uuid::now_v7(), self.version().await);
        self.repository.save(write, Uuid::now_v7(), &content).await
    }

    async fn correct(
        &self,
        id: Uuid,
        before: PriceListContent,
        after: PriceListContent,
    ) -> Result<(), UseCaseError> {
        let write = self.write(id, self.version().await);
        let corrections = Corrections::between(&before, &after);
        self.repository.correct(write, &after, &corrections).await
    }

    async fn read(&self, id: Uuid, today: Date) -> StoredPriceList {
        let found = self.repository.find(self.ids(), id, today);
        found.await.unwrap().unwrap()
    }

    /// Name, whether it was removed, and the price.
    async fn prices(&self, id: Uuid, today: Date) -> Vec<(String, bool, i64)> {
        let prices = self.read(id, today).await.prices.into_iter();
        let shown = prices.map(|one| {
            let cents = one.price.price_cents;
            (one.floor_plan_name, one.is_floor_plan_removed, cents)
        });
        shown.collect()
    }

    /// At the instant that the test needs.
    async fn remove_plan(&self, id: Uuid, at: OffsetDateTime) {
        let found = self.scene.find(self.id).await.unwrap();
        let mut plans = found.floor_plans.iter().map(|plan| &plan.floor_plan);
        let plan = plans.find(|plan| plan.record().id == id).unwrap();
        let after = plan.touched(plan.record().version).unwrap();
        let kind = DevelopmentEventKind::FloorPlanRemoved;
        self.scene.change_plan(kind, plan, after).await.unwrap();
        sqlx::query("UPDATE properties.floor_plans SET deleted_at = $1 WHERE id = $2")
            .bind(at)
            .bind(id)
            .execute(&self.scene.pool)
            .await
            .unwrap();
    }

    async fn rows(&self, id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM properties.price_list_prices WHERE price_list_id = $1",
        )
        .bind(id)
        .fetch_one(&self.scene.pool)
        .await
        .unwrap()
    }
}

fn shown(name: &str, is_removed: bool, cents: i64) -> (String, bool, i64) {
    (name.into(), is_removed, cents)
}

#[sqlx::test(migrations = false)]
async fn a_removed_floor_plan_is_only_in_the_earlier_lists_of_when_it_existed(pool: PgPool) {
    let lists = Lists::new(Scene::new(&pool).await).await;
    let gone = lists.scene.plan(lists.id, sized("1 quarto", 48, 1)).await;
    let kept = lists.scene.plan(lists.id, sized("2 quartos", 65, 2)).await;
    let february = date!(2027 - 02 - 01);
    let january = lists
        .save(content(date!(2027 - 01 - 01), &[(gone, 10), (kept, 20)]))
        .await
        .unwrap();
    let next = lists.save(content(february, &[(gone, 11), (kept, 21)]));
    let next = next.await.unwrap();
    let last = lists.save(content(MARCH, &[(gone, 12), (kept, 22)]));
    let last = last.await.unwrap();
    // 23:59 of January 31 in São Paulo, already February in UTC.
    lists
        .remove_plan(gone, time::macros::datetime!(2027-02-01 02:59 UTC))
        .await;

    let only_kept = |cents| vec![shown("2 quartos", false, cents)];
    let day = date!(2027 - 01 - 31);
    assert_eq!(
        lists.read(january, day).await.state,
        PriceListState::InForce
    );
    assert_eq!(lists.prices(january, day).await, only_kept(20));
    assert_eq!(lists.read(next, day).await.state, PriceListState::Waiting);
    assert_eq!(lists.prices(next, day).await, only_kept(21));
    // It becomes an earlier one, and shows what was offered.
    let both = vec![shown("1 quarto", true, 10), shown("2 quartos", false, 20)];
    assert_eq!(lists.prices(january, february).await, both);
    // It did not exist any more when this one started.
    assert_eq!(lists.read(next, MARCH).await.state, PriceListState::Earlier);
    assert_eq!(lists.prices(next, MARCH).await, only_kept(21));
    // From 00:00 of February 1 on, it did.
    sqlx::query("UPDATE properties.floor_plans SET deleted_at = $1 WHERE id = $2")
        .bind(time::macros::datetime!(2027-02-01 03:00 UTC))
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(lists.prices(next, MARCH).await.len(), 2);
    assert_eq!(lists.prices(last, MARCH).await, only_kept(22));
}

#[sqlx::test(migrations = false)]
async fn a_correction_keeps_the_prices_of_removed_floor_plans(pool: PgPool) {
    let lists = Lists::new(Scene::new(&pool).await).await;
    let gone = lists.scene.plan(lists.id, sized("1 quarto", 48, 1)).await;
    let kept = lists.scene.plan(lists.id, sized("2 quartos", 65, 2)).await;
    let first = date!(2026 - 01 - 01);
    let both = lists.save(content(first, &[(gone, 10), (kept, 20)]));
    let both = both.await.unwrap();
    let only_gone = lists.save(content(date!(2026 - 02 - 01), &[(gone, 11)]));
    let only_gone = only_gone.await.unwrap();
    let only_kept = lists.save(content(date!(2026 - 03 - 01), &[(kept, 22)]));
    let only_kept = only_kept.await.unwrap();
    let removed_at = time::macros::datetime!(2026-12-25 12:00 UTC);
    lists.remove_plan(gone, removed_at).await;

    let before = content(first, &[(kept, 20)]);
    let after = content(first, &[(kept, 25)]);
    lists.correct(both, before, after).await.unwrap();
    let expected = vec![shown("1 quarto", true, 10), shown("2 quartos", false, 25)];
    assert_eq!(lists.prices(both, TODAY).await, expected);

    // Nothing else has a price in it, and its day is still corrected.
    let moved = content(date!(2026 - 02 - 02), &[]);
    let before = content(date!(2026 - 02 - 01), &[]);
    lists.correct(only_gone, before, moved).await.unwrap();
    let corrected = lists.read(only_gone, TODAY).await;
    assert_eq!(corrected.price_list.starts_on, date!(2026 - 02 - 02));
    assert_eq!(lists.rows(only_gone).await, 1);

    let third = date!(2026 - 03 - 01);
    let emptied = lists.correct(
        only_kept,
        content(third, &[(kept, 22)]),
        content(third, &[]),
    );
    assert_eq!(status(emptied.await), 422);
    assert_eq!(lists.rows(only_kept).await, 1);
    let removed = lists.correct(both, content(first, &[]), content(first, &[(gone, 1)]));
    assert_eq!(status(removed.await), 422);

    let page = PageRequest::default();
    let changes = lists.repository.list_changes(lists.ids(), both, page);
    let (changes, total) = changes.await.unwrap();
    assert_eq!(total, 1);
    let cents = |price: Option<PlanPrice>| price.unwrap().price_cents;
    assert_eq!((cents(changes[0].from), cents(changes[0].to)), (20, 25));
    assert_eq!(changes[0].floor_plan_name.as_deref(), Some("2 quartos"));
    let changes = lists.repository.list_changes(lists.ids(), only_gone, page);
    let (from, to) = changes.await.unwrap().0[0].days.unwrap();
    assert_eq!((from.starts_on.day(), to.starts_on.day()), (1, 2));
    let page = PageRequest::default();
    let history = lists
        .scene
        .repository
        .list_history(lists.ids().0, lists.id, page);
    let (history, _) = history.await.unwrap();
    assert_eq!(history[0].kind, DevelopmentEventKind::PriceListCorrected);
    assert_eq!(history[0].price_list_starts_on, Some(date!(2026 - 02 - 02)));
}

#[sqlx::test(migrations = false)]
async fn of_two_lists_typed_on_the_same_page_only_one_enters(pool: PgPool) {
    let lists = Lists::new(Scene::new(&pool).await).await;
    let plan = lists.scene.plan(lists.id, two_bedrooms()).await;
    let version = lists.version().await;
    let send = |starts_on, action_id| {
        let write = lists.write(Uuid::now_v7(), version);
        let content = content(starts_on, &[(plan, 1)]);
        let repository = &lists.repository;
        async move { repository.save(write, action_id, &content).await }
    };
    let (one, other) = tokio::join!(send(TODAY, Uuid::now_v7()), send(MARCH, Uuid::now_v7()));
    assert_ne!(one.is_ok(), other.is_ok());
    assert_eq!(status(one.and(other)), 409);
    assert_eq!(lists.version().await, version + 1);

    let version = lists.version().await;
    let action_id = Uuid::now_v7();
    let send = || {
        let write = lists.write(Uuid::now_v7(), version);
        let content = content(date!(2027 - 06 - 01), &[(plan, 1)]);
        let repository = &lists.repository;
        async move { repository.save(write, action_id, &content).await }
    };
    let (one, other) = tokio::join!(send(), send());
    assert_eq!(one.unwrap(), other.unwrap(), "the same send");

    let taken = lists.save(content(date!(2027 - 06 - 01), &[(plan, 1)]));
    assert_eq!(status(taken.await), 422);
    let theirs = lists.scene.register(named("Outro")).await;
    let theirs = theirs.development.record().id;
    let theirs = lists.scene.plan(theirs, two_bedrooms()).await;
    let mixed = lists.save(content(date!(2027 - 07 - 01), &[(plan, 1), (theirs, 1)]));
    assert_eq!(status(mixed.await), 422);
    let page = PageRequest::default();
    let (_, total) = lists
        .repository
        .list(lists.ids(), TODAY, page)
        .await
        .unwrap();
    assert_eq!(total, 2, "nothing of what was refused stays");
}

#[sqlx::test(migrations = false)]
async fn removing_a_waiting_list_takes_its_prices_and_keeps_the_history(pool: PgPool) {
    let lists = Lists::new(Scene::new(&pool).await).await;
    let plan = lists.scene.plan(lists.id, two_bedrooms()).await;
    let today = clock::business_date(clock::now());
    let current = lists.save(content(today, &[(plan, 1)])).await.unwrap();
    let tomorrow = today.next_day().unwrap();
    let waiting = lists.save(content(tomorrow, &[(plan, 2)])).await.unwrap();
    let before = content(tomorrow, &[(plan, 2)]);
    let after = content(tomorrow, &[(plan, 3)]);
    lists.correct(waiting, before, after).await.unwrap();
    let refused = lists.write(current, lists.version().await);
    assert_eq!(status(lists.repository.remove(refused).await), 409);
    let late = lists.write(waiting, 1);
    assert_eq!(status(lists.repository.remove(late).await), 409);
    let write = lists.write(waiting, lists.version().await);
    lists.repository.remove(write).await.unwrap();
    assert_eq!(lists.rows(waiting).await, 0);
    let page = PageRequest::default();
    let history = lists
        .scene
        .repository
        .list_history(lists.ids().0, lists.id, page);
    let (history, _) = history.await.unwrap();
    assert_eq!(history[0].kind, DevelopmentEventKind::PriceListRemoved);
    assert_eq!(history[0].price_list_starts_on, None);
}

#[sqlx::test(migrations = false)]
async fn a_list_that_started_is_not_removed_after_its_first_day_moves(pool: PgPool) {
    let lists = Lists::new(Scene::new(&pool).await).await;
    let plan = lists.scene.plan(lists.id, two_bedrooms()).await;
    let today = clock::business_date(clock::now());
    let after = |days| today + time::Duration::days(days);
    let started = lists.save(content(today, &[(plan, 1)])).await.unwrap();
    let moved = content(after(1), &[(plan, 2)]);
    let corrected = lists.correct(started, content(today, &[(plan, 1)]), moved.clone());
    corrected.await.unwrap();
    // A second correction does not hide the first one.
    let again = lists.correct(started, moved, content(after(2), &[(plan, 2)]));
    again.await.unwrap();
    let refused = lists.write(started, lists.version().await);
    let refused = lists.repository.remove(refused).await.err().unwrap();
    assert_eq!(refused.body().error.code, "refused");
    assert_eq!(lists.rows(started).await, 1);
    let page = PageRequest::new(Some(2), Some(1)).unwrap();
    let changes = lists.repository.list_changes(lists.ids(), started, page);
    let (changes, total) = changes.await.unwrap();
    assert_eq!((changes.len(), total), (1, 3));
    let stored = lists.read(started, today).await.price_list;
    assert!(stored.started_before_a_correction);

    let waiting = lists.save(content(after(3), &[(plan, 1)])).await.unwrap();
    let moved = content(after(4), &[(plan, 1)]);
    let corrected = lists.correct(waiting, content(after(3), &[(plan, 1)]), moved);
    corrected.await.unwrap();
    let page = PageRequest::new(Some(2), Some(1)).unwrap();
    let (second, total) = lists
        .repository
        .list(lists.ids(), today, page)
        .await
        .unwrap();
    assert_eq!((second.len(), total), (1, 2));
    assert_eq!(second[0].0.id, started);
    let found = lists.scene.repository.find(lists.ids().0, lists.id, today);
    let next = found.await.unwrap().unwrap().next_price_list.unwrap();
    assert!(next.started_before_a_correction);
    let write = lists.write(waiting, lists.version().await);
    lists.repository.remove(write).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_removed_development_keeps_its_lists_as_they_are_and_has_no_notice(pool: PgPool) {
    let lists = Lists::new(Scene::new(&pool).await).await;
    let plan = lists.scene.plan(lists.id, two_bedrooms()).await;
    let mut ending = content(TODAY, &[(plan, 1)]);
    ending.days.ends_on = Some(TODAY);
    let id = lists.save(ending.clone()).await.unwrap();
    let account = lists.scene.workspace_id();
    let noticed = async || {
        let page = PageRequest::default();
        let notices = lists.repository.list_notices(account, TODAY, TODAY, page);
        notices.await.unwrap().1
    };
    assert_eq!(noticed().await, 1);
    let set_removed = async |is_removed: bool| {
        let sql = "UPDATE properties.developments SET deleted_at = CASE WHEN $1 THEN now() END, \
                   removed_by_member_id = CASE WHEN $1 THEN id END";
        let done = sqlx::query(sql).bind(is_removed).execute(&pool).await;
        done.unwrap();
    };
    set_removed(true).await;
    assert_eq!(noticed().await, 0);
    set_removed(false).await;
    // Without the removal of the development, this one could still be erased.
    let waiting = lists.save(content(MARCH, &[(plan, 1)])).await.unwrap();
    let version = lists.version().await;
    set_removed(true).await;
    let write = || lists.write(id, version);
    let key = Uuid::now_v7();
    let none = Corrections::default();
    let next = content(date!(2027 - 04 - 01), &[(plan, 1)]);
    let repository = &lists.repository;
    let answers = [
        repository.save(write(), key, &next).await.map(|_| ()),
        repository.correct(write(), &ending, &none).await,
        repository.remove(lists.write(waiting, version)).await,
    ];
    for answer in answers {
        assert_eq!(answer.err().unwrap().body().error.code, "refused");
    }
    assert_eq!(lists.rows(id).await, 1);
    assert_eq!(lists.rows(waiting).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_plan_added_while_a_list_is_saved_never_stays_out_in_silence(pool: PgPool) {
    let lists = Lists::new(Scene::new(&pool).await).await;
    let plan = lists.scene.plan(lists.id, two_bedrooms()).await;
    let version = lists.version().await;
    let write = lists.write(Uuid::now_v7(), version);
    let typed = content(TODAY, &[(plan, 1)]);
    let (saved, _) = tokio::join!(
        lists.repository.save(write, Uuid::now_v7(), &typed),
        lists.scene.plan(lists.id, sized("3 quartos", 90, 3)),
    );
    // Either the list entered before the plan, or the page that typed it is an old one.
    let expected = match saved {
        Ok(_) => version + 2,
        Err(error) => {
            assert_eq!(error.body().error.code, "conflict");
            version + 1
        }
    };
    assert_eq!(lists.version().await, expected);
}

#[sqlx::test(migrations = false)]
async fn the_notice_leaves_with_a_newer_list_or_without_a_floor_plan_to_offer(pool: PgPool) {
    let lists = Lists::new(Scene::new(&pool).await).await;
    let plan = lists.scene.plan(lists.id, two_bedrooms()).await;
    let ending = PriceListContent {
        days: PriceListDays {
            starts_on: TODAY,
            ends_on: Some(date!(2026 - 12 - 31)),
        },
        ..content(TODAY, &[(plan, 1)])
    };
    lists.save(ending).await.unwrap();
    let noticed = async |today: Date| {
        let until = today + time::Duration::days(5);
        let page = PageRequest::default();
        let account = lists.scene.workspace_id();
        let notices = lists.repository.list_notices(account, today, until, page);
        let (notices, total) = notices.await.unwrap();
        assert_eq!(notices.len() as u64, total);
        total
    };
    let expected = [
        (TODAY, 0),
        (date!(2026 - 12 - 26), 1),
        (date!(2027 - 12 - 31), 1),
    ];
    for (today, expected) in expected {
        assert_eq!(noticed(today).await, expected, "{today}");
    }
    let found = lists.scene.find(lists.id).await.unwrap();
    let before = &found.floor_plans[0].floor_plan;
    let kind = DevelopmentEventKind::FloorPlanChanged;
    let gone = before.checked(1, Availability::Unavailable, TODAY).unwrap();
    let change = lists.scene.change_plan(kind, before, gone.clone());
    change.await.unwrap();
    assert_eq!(noticed(MARCH).await, 0);
    let back = gone.checked(2, Availability::Available, TODAY).unwrap();
    lists.scene.change_plan(kind, &gone, back).await.unwrap();
    assert_eq!(noticed(MARCH).await, 1);
    lists.remove_plan(plan, clock::now()).await;
    assert_eq!(noticed(MARCH).await, 0, "its only one was removed");
    let other = lists.scene.plan(lists.id, sized("3 quartos", 90, 3)).await;
    assert_eq!(noticed(MARCH).await, 1);
    let mut short = content(date!(2027 - 06 - 01), &[(other, 2)]);
    short.days.ends_on = Some(date!(2027 - 06 - 03));
    lists.save(short).await.unwrap();
    assert_eq!(noticed(MARCH).await, 0);
    let before = date!(2027 - 05 - 31);
    assert_eq!(noticed(before).await, 0, "it did not start");
    assert_eq!(noticed(date!(2027 - 06 - 01)).await, 1);
}

#[sqlx::test(migrations = false)]
async fn another_account_reads_and_writes_no_price_list(pool: PgPool) {
    let lists = Lists::new(Scene::new(&pool).await).await;
    let plan = lists.scene.plan(lists.id, two_bedrooms()).await;
    let ending = PriceListContent {
        days: PriceListDays {
            starts_on: date!(2020 - 01 - 01),
            ends_on: Some(date!(2020 - 01 - 02)),
        },
        ..content(TODAY, &[(plan, 1)])
    };
    let id = lists.save(ending.clone()).await.unwrap();
    let version = lists.version().await;
    let bia = Scene::of(&pool);
    let ids = (bia.workspace_id(), lists.id);
    let repository = &lists.repository;
    let page = PageRequest::default();
    assert!(repository.find(ids, id, TODAY).await.unwrap().is_none());
    assert_eq!(repository.list(ids, TODAY, page).await.unwrap().1, 0);
    let changes = repository.list_changes(ids, id, page).await.unwrap();
    assert_eq!(changes.1, 0);
    let notices = repository.list_notices(ids.0, TODAY, TODAY, page);
    assert_eq!(notices.await.unwrap().1, 0);
    let write = || PriceListWrite {
        workspace_id: bia.workspace_id(),
        ..lists.write(id, version)
    };
    let saved = repository.save(write(), Uuid::now_v7(), &ending).await;
    assert_eq!(status(saved), 409);
    let same = Corrections::default();
    let corrected = repository.correct(write(), &ending, &same).await;
    assert_eq!(status(corrected), 409);
    assert_eq!(status(repository.remove(write()).await), 409);
    assert_eq!((lists.version().await, lists.rows(id).await), (version, 1));
}
