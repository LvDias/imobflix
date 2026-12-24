//! A departure and the cards of the funnel at the same instant (ADR 0003).
use super::*;

async fn card(router: &Router, session: &str, contact: Uuid) -> Uuid {
    let body = json!({ "contact_id": contact });
    create(router, session, "/api/deals", body).await
}

/// What `session` sends to put the card in a stage, with the version of now.
async fn placing(router: &Router, session: &str, deal: Uuid, place: Value) -> (String, Value) {
    let uri = format!("/api/deals/{deal}");
    let body = with_version(router, session, &uri, place).await;
    (format!("{uri}/place"), body)
}

fn assert_conflict((status, answer): (u16, Value)) {
    let code = &answer["error"]["code"];
    assert_eq!((status, code), (409, &json!("conflict")), "{answer}");
}

/// Who moves the card is the first in line for the stage, and the departure does not wait for it.
#[sqlx::test(migrations = false)]
async fn a_departure_and_a_card_moved_at_the_same_time_never_stop_each_other(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let deal = card(&router, &of_bia, contact).await;
    let [new, documentation] = stages_of(&router, &of_ana).await;
    let mine = preview(&router, &of_bia, "").await;
    let place = json!({ "stage_id": documentation, "place": "first" });
    let (uri, place) = placing(&router, &of_ana, deal, place).await;

    let mut stage = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.stages WHERE id = $1 FOR UPDATE")
        .bind(documentation)
        .execute(&mut *stage)
        .await
        .unwrap();
    let left = async {
        wait_for_locks(&pool, 1).await;
        let left = leave(&app, workspace_id, &bia, bia_id, version(&mine)).await;
        stage.commit().await.unwrap();
        left
    };
    let both = async { tokio::join!(call(&router, &of_ana, "POST", &uri, place), left) };
    let (moved, left) = tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("the departure waited for the stage");
    left.unwrap();
    assert_conflict(moved);
    let stage_id = text(&pool, "SELECT stage_id::text FROM customers.deals").await;
    assert_eq!(stage_id, new.to_string());
}

#[sqlx::test(migrations = false)]
async fn the_cards_of_others_move_and_a_stage_is_renamed_during_a_departure(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let house = register(&router, &of_ana, "Cliente da casa", Some("agency")).await;
    let staying = card(&router, &of_ana, house).await;
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let leaving = card(&router, &of_bia, contact).await;
    let visit = create(
        &router,
        &of_ana,
        "/api/stages",
        json!({ "name": "Vistoria" }),
    )
    .await;
    let to_visit = json!({ "stage_id": visit, "place": "first" });
    on_deal(&router, &of_ana, leaving, "place", to_visit.clone()).await;
    let [_, documentation] = stages_of(&router, &of_ana).await;
    let to_documentation = json!({ "stage_id": documentation, "place": "first" });
    let (leaving_uri, leaving_place) = placing(&router, &of_ana, leaving, to_documentation).await;
    let (staying_uri, staying_place) = placing(&router, &of_ana, staying, to_visit).await;
    let mine = preview(&router, &of_bia, "").await;

    let departure = start_leaving(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    let stage_uri = format!("/api/stages/{visit}");
    for (method, uri, body) in [
        ("POST", &staying_uri, staying_place),
        ("PATCH", &stage_uri, json!({ "name": "Vistoria marcada" })),
    ] {
        let answer = call(&router, &of_ana, method, uri, body);
        let (status, answer) = tokio::time::timeout(Duration::from_secs(10), answer)
            .await
            .unwrap_or_else(|_| panic!("{uri} waited for the departure"));
        assert_eq!(status, 200, "{uri} {answer}");
    }
    let release = async {
        wait_for_locks(&pool, 1).await;
        departure.commit().await.unwrap();
    };
    let moved = call(&router, &of_ana, "POST", &leaving_uri, leaving_place);
    let (moved, ()) = tokio::join!(moved, release);
    assert_conflict(moved);
    let stages = "SELECT string_agg(DISTINCT stage_id::text, ' ') FROM customers.deals";
    assert_eq!(text(&pool, stages).await, visit.to_string());
}

/// The one who moves already wrote the card: the departure reads it where it is now.
#[sqlx::test(migrations = false)]
async fn a_departure_waits_for_the_card_being_moved_and_never_records_the_old_stage(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let deal = card(&router, &of_bia, contact).await;
    let [new, documentation] = stages_of(&router, &of_ana).await;
    // In Documentação by Bia, the deal would be held. Ana takes it out, so it goes.
    let place = json!({ "stage_id": documentation, "place": "first" });
    on_deal(&router, &of_bia, deal, "place", place).await;
    let mine = preview(&router, &of_bia, "").await;
    assert_eq!(mine["held"]["deals"], 1);
    let place = json!({ "stage_id": new, "place": "first" });
    let (uri, place) = placing(&router, &of_ana, deal, place).await;

    // The history is written after the card.
    let mut history = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE customers.activities IN SHARE MODE")
        .execute(&mut *history)
        .await
        .unwrap();
    let left = async {
        wait_for_locks(&pool, 1).await;
        leave(&app, workspace_id, &bia, bia_id, version(&mine)).await
    };
    let release = async {
        wait_for_locks(&pool, 2).await;
        history.commit().await.unwrap();
    };
    let moved = call(&router, &of_ana, "POST", &uri, place);
    let ((status, answer), left, ()) = tokio::join!(moved, left, release);
    assert_eq!(status, 200, "{answer}");
    assert!(matches!(left, Err(UseCaseError::Conflict(_))), "{left:?}");
    let recorded = "SELECT string_agg(status, ' ') FROM customers.departure_deals";
    assert_eq!(text(&pool, recorded).await, "");

    let mine = preview(&router, &of_bia, "").await;
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    assert_eq!(text(&pool, recorded).await, "left");
}

/// Four cards of one customer, by id: the one that moves, one in another stage, and two in the stage `new` with no
/// place between them. Returns them with the move that has to spread the two.
async fn crowded(
    pool: &PgPool,
    router: &Router,
    session: &str,
    of_ana: &str,
    contact: Uuid,
) -> ([Uuid; 4], (String, Value)) {
    let mut cards = [Uuid::nil(); 4];
    for id in &mut cards {
        *id = card(router, session, contact).await;
    }
    assert!(cards.is_sorted(), "the test needs this order: {cards:?}");
    let [moved, elsewhere, above, below] = cards;
    let other = create(router, of_ana, "/api/stages", json!({ "name": "Vistoria" })).await;
    for deal in [moved, elsewhere] {
        let place = json!({ "stage_id": other, "place": "first" });
        on_deal(router, of_ana, deal, "place", place).await;
    }
    for (deal, position) in [(above, 0_i64), (below, 1)] {
        sqlx::query("UPDATE customers.deals SET position = $2 WHERE id = $1")
            .bind(deal)
            .bind(position)
            .execute(pool)
            .await
            .unwrap();
    }
    let [new, _] = stages_of(router, of_ana).await;
    let place = json!({ "stage_id": new, "place": "after", "after_deal_id": above });
    (cards, placing(router, of_ana, moved, place).await)
}

async fn hold_deal(pool: &PgPool, deal: Uuid) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.deals WHERE id = $1 FOR UPDATE")
        .bind(deal)
        .execute(&mut *held)
        .await
        .unwrap();
    held
}

/// The departure has the first card and waits for the second when the move starts. Holding the last two
/// before asking for the first would stop both.
#[sqlx::test(migrations = false)]
async fn a_departure_and_the_spread_of_a_stage_lock_the_deals_in_one_order(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let ([_, elsewhere, ..], (uri, place)) =
        crowded(&pool, &router, &of_bia, &of_ana, contact).await;
    let mine = preview(&router, &of_bia, "").await;

    let held = hold_deal(&pool, elsewhere).await;
    let moved = async {
        wait_for_locks(&pool, 1).await;
        call(&router, &of_ana, "POST", &uri, place).await
    };
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let left = leave(&app, workspace_id, &bia, bia_id, version(&mine));
    let (left, moved, ()) = tokio::join!(left, moved, release);
    left.unwrap();
    assert_conflict(moved);
}

#[sqlx::test(migrations = false)]
async fn an_erasure_and_the_spread_of_a_stage_lock_the_deals_in_one_order(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, ..]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let contact = register(&router, &of_ana, "Cliente da casa", Some("agency")).await;
    let ([_, elsewhere, ..], (uri, place)) =
        crowded(&pool, &router, &of_ana, &of_ana, contact).await;

    let held = hold_deal(&pool, elsewhere).await;
    let moved = async {
        wait_for_locks(&pool, 1).await;
        call(&router, &of_ana, "POST", &uri, place).await
    };
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let erase_uri = format!("/api/contacts/{contact}/anonymize");
    let name = json!({ "name": "Cliente da casa" });
    let erased = call(&router, &of_ana, "POST", &erase_uri, name);
    let ((status, answer), moved, ()) = tokio::join!(erased, moved, release);
    assert_eq!(status, 204, "{answer}");
    assert_conflict(moved);
}

/// Caio attended a deal that went with Bia. The row that names him goes, and nothing else of that deal changes.
#[sqlx::test(migrations = false)]
async fn a_deal_that_left_with_somebody_else_is_not_written_by_the_next_departure(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [_, bia, caio]) = agency(&pool).await;
    let [of_bia, of_caio] = [bia.sign_in(&router).await, caio.sign_in(&router).await];
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let deal = card(&router, &of_bia, contact).await;
    sqlx::query(
        "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
         VALUES ($1, $2, $3, 9)",
    )
    .bind(workspace_id)
    .bind(deal)
    .bind(caio.user_id)
    .execute(&pool)
    .await
    .unwrap();
    let mine = preview(&router, &of_bia, "").await;
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();

    let written = "SELECT concat_ws(' ', d.transferred_at IS NOT NULL, d.version, d.updated_at, \
         (SELECT count(*) FROM customers.activities a WHERE a.deal_id = d.id), \
         (SELECT count(*) FROM kernel.outbox o WHERE strpos(o.payload::text, d.id::text) > 0)) \
         FROM customers.deals d";
    let assignees = "SELECT count(*)::text FROM customers.deal_assignees";
    let before = text(&pool, written).await;
    assert!(before.starts_with("t "), "{before}");
    assert_eq!(text(&pool, assignees).await, "1");
    let mine = preview(&router, &of_caio, "").await;
    leave(&app, workspace_id, &caio, caio_id, version(&mine))
        .await
        .unwrap();
    assert_eq!(text(&pool, written).await, before);
    assert_eq!(text(&pool, assignees).await, "0");
}
