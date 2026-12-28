use async_trait::async_trait;
use auth::{AppointmentHours, InMemoryPushGateway, PushGateway, PushOutcome, PushSubscription};
use time::OffsetDateTime;
use tokio::sync::Barrier;

use super::customer_ownership::{agency, member_of, register};
use super::*;
use crate::appointments::AppointmentsOfCustomers;

const URI: &str = "/api/me/push-device";

/// Changes something when a device is asked about: after the list, and before its claim.
struct Meanwhile {
    hours: AppointmentsOfCustomers,
    pool: PgPool,
    sql: &'static str,
}

#[async_trait]
impl AppointmentHours for Meanwhile {
    async fn between(
        &self,
        actor: &Actor,
        from: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Vec<OffsetDateTime>, UseCaseError> {
        let hours = self.hours.between(actor, from, until).await?;
        assert_eq!(hours.len(), 1);
        sqlx::query(self.sql).execute(&self.pool).await?;
        Ok(hours)
    }
}

/// Answers nobody until two are waiting.
struct AnswersInPairs(Barrier);

#[async_trait]
impl PushGateway for AnswersInPairs {
    fn public_key(&self) -> &str {
        ""
    }

    fn accepts(&self, _subscription: &PushSubscription) -> bool {
        true
    }

    async fn send(
        &self,
        _subscription: &PushSubscription,
        _text: &str,
        _time_to_live: time::Duration,
    ) -> PushOutcome {
        self.0.wait().await;
        PushOutcome::Sent
    }
}

struct Scene {
    pool: PgPool,
    app: PgPool,
    auth: AuthContext,
    router: Router,
    push: Arc<InMemoryPushGateway>,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        let app = app_role_pool(pool).await;
        let push = Arc::new(InMemoryPushGateway::default());
        let gateway: Arc<dyn PushGateway> = push.clone();
        let auth = auth_context(
            app.clone(),
            Arc::new(InMemoryEmailGateway::default()),
            Arc::new(InMemoryWhatsAppGateway::default()),
        )
        .with_push_gateway(Some(gateway));
        let router = router_with_limits(
            app.clone(),
            auth.clone(),
            UploadLimits::default(),
            BodyLimits::default(),
        );
        Self {
            pool: pool.clone(),
            app,
            auth,
            router: showing_the_active_account(router),
            push,
        }
    }

    async fn turn_on(&self, session: &str, browser: &str) {
        let body = json!({
            "endpoint": format!("https://push.example.com/{browser}"), "p256dh": "key", "auth": "secret",
        });
        let (status, answer) = call(&self.router, session, "PUT", URI, body).await;
        assert_eq!(status, 204, "{answer}");
    }

    async fn is_on(&self, session: &str) -> bool {
        let (status, answer) = get_as(&self.router, session, URI).await;
        assert_eq!(status, 200, "{answer}");
        assert_eq!(answer["data"]["public_key"], "invented-public-key");
        answer["data"]["is_on"].as_bool().unwrap()
    }

    /// One round of the routine.
    async fn round(&self) {
        let appointments = Arc::new(AppointmentsOfCustomers(self.app.clone()));
        let notices = auth::push_notices(&self.auth, appointments).unwrap();
        notices.handle().await.unwrap();
    }

    async fn follow_up(&self, session: &str, person: &Person, contact: Uuid) {
        let body = json!({
            "action": "Visita reservada", "due_on": "2027-01-10", "due_time": "10:00",
            "assignee_id": member_of(&self.pool, person).await, "contact_id": contact,
        });
        let (status, answer) = call(&self.router, session, "POST", "/api/follow-ups", body).await;
        assert_eq!(status, 201, "{answer}");
    }

    /// The minutes from now to the only follow-up.
    async fn is_in(&self, minutes: i32) {
        sqlx::query(
            "UPDATE customers.follow_ups SET due_on = moment.at::date, due_time = moment.at::time \
             FROM (SELECT date_trunc('minute', now() AT TIME ZONE 'America/Sao_Paulo') \
             + make_interval(mins => $1) AS at) moment",
        )
        .bind(minutes)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn change(&self, sql: &'static str, id: Uuid) {
        sqlx::query(sql).bind(id).execute(&self.pool).await.unwrap();
    }

    /// The browsers told since the last time that it was asked.
    fn told_after(&self, count: &mut usize) -> Vec<String> {
        let sent = self.push.sent().split_off(*count);
        *count += sent.len();
        let prefix = "https://push.example.com/";
        let browsers = sent
            .into_iter()
            .map(|(address, _)| address.replace(prefix, ""));
        browsers.collect()
    }

    async fn devices(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.push_devices")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn a_device_is_told_once_before_the_hour_and_never_after(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&scene.router).await;
    scene.turn_on(&session, "phone").await;
    let contact = register(&scene.router, &session, "Eva Reservada", None).await;
    scene.follow_up(&session, &ana, contact).await;
    let mut count = 0;

    for minutes in [12, 0, -1] {
        scene.is_in(minutes).await;
        scene.round().await;
        assert!(scene.told_after(&mut count).is_empty(), "{minutes}");
    }

    // Two copies of the API at the same time, and one more round.
    scene.is_in(5).await;
    tokio::join!(scene.round(), scene.round());
    scene.round().await;
    assert_eq!(scene.told_after(&mut count), ["phone"]);
    let hour: String = sqlx::query_scalar(
        "SELECT 'Você tem um compromisso às ' || to_char(due_time, 'HH24:MI') FROM customers.follow_ups",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(scene.push.sent()[0].1, hour);

    scene.is_in(8).await;
    scene.round().await;
    assert_eq!(
        scene.told_after(&mut count),
        ["phone"],
        "moved to another hour"
    );

    for sql in [
        "UPDATE customers.follow_ups SET completed_at = now() WHERE $1::uuid IS NOT NULL",
        "UPDATE customers.follow_ups SET completed_at = NULL, deleted_at = now() WHERE $1::uuid IS NOT NULL",
    ] {
        scene.is_in(6).await;
        scene.change(sql, contact).await;
        scene.round().await;
        assert!(scene.told_after(&mut count).is_empty(), "{sql}");
    }
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_service_that_fails_for_now_is_tried_again_and_a_browser_that_is_gone_is_erased(
    pool: PgPool,
) {
    let scene = Scene::new(&pool).await;
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&scene.router).await;
    scene.turn_on(&session, "phone").await;
    let contact = register(&scene.router, &session, "Eva Reservada", None).await;
    scene.follow_up(&session, &ana, contact).await;
    scene.is_in(5).await;
    let mut count = 0;

    scene.push.answer(PushOutcome::Later);
    for _ in 0..3 {
        scene.round().await;
    }
    assert_eq!(scene.told_after(&mut count), ["phone", "phone"]);

    scene.is_in(7).await;
    scene.push.answer(PushOutcome::Refused);
    for _ in 0..2 {
        scene.round().await;
    }
    assert_eq!(scene.told_after(&mut count), ["phone"]);
    assert!(scene.is_on(&session).await);

    scene.is_in(9).await;
    scene.push.answer(PushOutcome::Gone);
    for _ in 0..2 {
        scene.round().await;
    }
    assert_eq!(scene.told_after(&mut count), ["phone"]);
    assert!(!scene.is_on(&session).await);
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn only_who_is_in_charge_now_and_still_sees_it_is_told(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let of_ana = ana.sign_in(&scene.router).await;
    let of_bia = bia.sign_in(&scene.router).await;
    scene.turn_on(&of_ana, "ana").await;
    scene.turn_on(&of_bia, "bia").await;
    let contact = register(&scene.router, &of_bia, "Eva Reservada", Some("broker")).await;
    scene.follow_up(&of_bia, &bia, contact).await;
    let mut count = 0;

    scene.is_in(4).await;
    scene.round().await;
    assert_eq!(scene.told_after(&mut count), ["bia"]);

    let give = "UPDATE customers.follow_ups SET assignee_id = $1";
    scene.change(give, ana.user_id).await;
    scene.round().await;
    assert_eq!(scene.told_after(&mut count), ["ana"]);

    // In charge again, of a customer that is now of somebody else.
    scene.change(give, bia.user_id).await;
    let hand_over = "UPDATE customers.contacts SET owner_member_id = $1, assignee_member_id = $1";
    scene.change(hand_over, member_of(&pool, &ana).await).await;
    scene.is_in(6).await;
    scene.round().await;
    assert!(scene.told_after(&mut count).is_empty());

    scene.change(give, ana.user_id).await;
    let suspend = "UPDATE auth.workspaces SET suspended_at = now() WHERE id = $1";
    scene.change(suspend, workspace_id).await;
    scene.round().await;
    assert!(scene.told_after(&mut count).is_empty(), "suspended");
    let lift = "UPDATE auth.workspaces SET suspended_at = NULL WHERE id = $1";
    scene.change(lift, workspace_id).await;
    let leave = "UPDATE auth.members SET deleted_at = now() WHERE user_id = $1";
    scene.change(leave, bia.user_id).await;
    scene.round().await;
    assert_eq!(scene.told_after(&mut count), ["ana"]);

    let (status, _) = call(&scene.router, &of_ana, "POST", "/api/sign-out", json!({})).await;
    assert!((200..300).contains(&status), "{status}");
    scene.is_in(8).await;
    scene.round().await;
    assert!(scene.told_after(&mut count).is_empty(), "signed out");
    assert_eq!(
        scene.devices().await,
        1,
        "the one of the session that ended is erased"
    );
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_browser_is_of_one_session_and_its_address_is_kept_encrypted(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let ana = Person::ana(&pool).await.sign_in(&scene.router).await;
    let bia = Person::bia(&pool, "owner")
        .await
        .sign_in(&scene.router)
        .await;
    assert!(!scene.is_on(&ana).await);
    scene.turn_on(&ana, "same").await;
    assert!(scene.is_on(&ana).await);
    scene.turn_on(&bia, "same").await;
    assert_eq!(
        (scene.is_on(&ana).await, scene.is_on(&bia).await),
        (false, true)
    );

    let shows: bool = sqlx::query_scalar(
        "SELECT position(convert_to('push.example.com', 'UTF8') IN subscription) > 0 \
         OR endpoint_hash LIKE '%example%' FROM auth.push_devices",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!shows);

    let unknown = json!({ "endpoint": "http://127.0.0.1/", "p256dh": "key", "auth": "secret" });
    for body in [unknown, json!({})] {
        let (status, answer) = call(&scene.router, &ana, "PUT", URI, body).await;
        assert_eq!(
            (status, &answer["error"]["field"]),
            (422, &json!("endpoint"))
        );
    }
    assert!(!scene.is_on(&ana).await);
    for _ in 0..2 {
        let (status, _) = call(&scene.router, &bia, "DELETE", URI, json!({})).await;
        assert_eq!(status, 204);
    }
    assert_eq!(scene.devices().await, 0);
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn without_the_key_there_is_no_route_and_no_routine(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for method in ["GET", "PUT", "DELETE"] {
        let (status, answer) = call(&router, &session, method, URI, json!({})).await;
        assert_eq!(status, 404, "{method} {answer}");
    }
    let (auth, _) = assistant_locks::contexts(&app);
    let appointments = Arc::new(AppointmentsOfCustomers(app.clone()));
    assert!(auth::push_notices(&auth, appointments.clone()).is_none());
    // It ends by itself.
    let routine = auth::send_push_notices(auth, appointments);
    tokio::time::timeout(Duration::from_secs(5), routine)
        .await
        .unwrap();
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn what_changes_between_the_list_and_the_claim_stops_the_notice(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&scene.router).await;
    scene.turn_on(&session, "phone").await;
    let contact = register(&scene.router, &session, "Eva Reservada", None).await;
    scene.follow_up(&session, &ana, contact).await;
    scene.is_in(5).await;

    for (sql, undo) in [
        (
            "UPDATE auth.sessions SET ended_at = now()",
            "UPDATE auth.sessions SET ended_at = NULL WHERE $1::uuid IS NOT NULL",
        ),
        (
            "UPDATE auth.sessions SET active_workspace_id = NULL",
            "UPDATE auth.sessions SET active_workspace_id = $1",
        ),
        (
            "UPDATE auth.members SET deleted_at = now()",
            "UPDATE auth.members SET deleted_at = NULL WHERE $1::uuid IS NOT NULL",
        ),
        (
            "UPDATE auth.workspaces SET suspended_at = now()",
            "UPDATE auth.workspaces SET suspended_at = NULL WHERE id = $1",
        ),
        (
            "UPDATE auth.workspaces SET deleted_at = now()",
            "UPDATE auth.workspaces SET deleted_at = NULL WHERE id = $1",
        ),
        (
            "UPDATE auth.users SET deleted_at = now()",
            "UPDATE auth.users SET deleted_at = NULL WHERE $1::uuid IS NOT NULL",
        ),
    ] {
        let meanwhile = Arc::new(Meanwhile {
            hours: AppointmentsOfCustomers(scene.app.clone()),
            pool: pool.clone(),
            sql,
        });
        let notices = auth::push_notices(&scene.auth, meanwhile).unwrap();
        notices.handle().await.unwrap();
        assert!(scene.push.sent().is_empty(), "{sql}");
        scene.change(undo, ana.workspace_id).await;
    }
    scene.round().await;
    assert_eq!(scene.push.sent().len(), 1);
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_slow_push_service_does_not_hold_the_other_devices(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&scene.router).await;
    scene.turn_on(&session, "phone").await;
    let other = ana.sign_in(&scene.router).await;
    scene.turn_on(&other, "computer").await;
    let contact = register(&scene.router, &session, "Eva Reservada", None).await;
    scene.follow_up(&session, &ana, contact).await;
    scene.is_in(5).await;

    let gateway: Arc<dyn PushGateway> = Arc::new(AnswersInPairs(Barrier::new(2)));
    let auth = scene.auth.clone().with_push_gateway(Some(gateway));
    let hours = Arc::new(AppointmentsOfCustomers(scene.app.clone()));
    let notices = auth::push_notices(&auth, hours).unwrap();
    tokio::time::timeout(Duration::from_secs(10), notices.handle())
        .await
        .expect("each one waits for the other")
        .unwrap();
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn two_tabs_at_once_end_with_one_device_saved(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let session = Person::ana(&pool).await.sign_in(&scene.router).await;
    for _ in 0..5 {
        tokio::join!(scene.turn_on(&session, "a"), scene.turn_on(&session, "b"));
        assert_eq!(scene.devices().await, 1);
        assert!(scene.is_on(&session).await);
    }
    scene.app.close().await;
}
