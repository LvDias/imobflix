use time::Duration;

use super::account_closure::{run as run_script, script};
use super::*;
use crate::dashboard_members;

const URI: &str = "/api/dashboards";
const ASKED: &str = "2020-01-10 09:00-03";

fn named(name: &str) -> Value {
    json!({ "name": name, "cards": [
        { "id": "open", "kind": "numbers", "title": "Abertos", "width": 1, "height": 1,
          "chart": "number", "source": "open_deals", "measures": ["count"] },
        { "id": "goal", "kind": "formula", "width": 1, "height": 1, "text": "={open}*2", "format": "number" }
    ] })
}

async fn made(router: &Router, session: &str, name: &str) -> String {
    let (status, body) = call(router, session, "POST", URI, named(name)).await;
    assert_eq!(status, 201, "{body}");
    format!("{URI}/{}", body["data"]["id"].as_str().unwrap())
}

async fn names(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT name FROM dashboards.dashboards ORDER BY name")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn use_account(router: &Router, session: &str, account: Uuid) {
    let choice = json!({ "workspace_id": account });
    let (status, body) = call(router, session, "PUT", "/api/active-workspace", choice).await;
    assert_eq!(status, 200, "{body}");
}

#[sqlx::test(migrations = false)]
async fn a_dashboard_is_of_one_person_in_one_account(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &bia, ana.workspace_id).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    use_account(&router, &of_bia, ana.workspace_id).await;

    let uri = made(&router, &of_ana, "Da Ana").await;
    let (status, body) = call(&router, &of_ana, "GET", &uri, json!({})).await;
    assert_eq!((status, &body["data"]["version"]), (200, &json!(1)));
    assert_eq!(body["data"]["cards"], named("")["cards"]);

    // An owner reads the dashboards of nobody, and neither does a colleague.
    let mut missing = named("Outro");
    missing["version"] = json!(1);
    let invented = format!("{URI}/{}", Uuid::now_v7());
    for account in [ana.workspace_id, bia.workspace_id] {
        use_account(&router, &of_bia, account).await;
        let (_, list) = get_as(&router, &of_bia, URI).await;
        assert_eq!(list, json!({ "data": [] }));
        for (method, body) in [
            ("GET", &json!({})),
            ("PUT", &missing),
            ("DELETE", &json!({})),
        ] {
            let real = call(&router, &of_bia, method, &uri, body.clone()).await;
            assert_eq!(real.0, 404, "{method}");
            let other = call(&router, &of_bia, method, &invented, body.clone()).await;
            assert_eq!(real, other, "{method}");
        }
    }

    let (status, body) = call(&router, &of_ana, "PUT", &uri, missing.clone()).await;
    assert_eq!((status, &body["data"]["version"]), (200, &json!(2)));
    let (status, _) = call(&router, &of_ana, "PUT", &uri, missing).await;
    assert_eq!(status, 409);
    let (status, _) = call(&router, &of_ana, "DELETE", &uri, json!({})).await;
    assert_eq!(status, 204);
    assert!(names(&pool).await.is_empty());

    let arranged = "SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%dashboard%'";
    let told: i64 = sqlx::query_scalar(arranged).fetch_one(&pool).await.unwrap();
    assert_eq!(told, 0, "the arrangement of a person is not audited");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn every_role_arranges_a_dashboard_and_what_is_wrong_is_told_by_its_field(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    for role in ["owner", "assistant", "finance"] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(ana.user_id)
            .execute(&pool)
            .await
            .unwrap();
        made(&router, &session, role).await;
    }
    let with = |place: usize, key: &str, value: Value| {
        let mut body = named("Painel");
        body["cards"][place][key] = value;
        body
    };
    for (body, field) in [
        (with(0, "period", json!("ontem")), "cards[0].period"),
        (with(0, "source", json!("salaries")), "cards[0].source"),
        (with(0, "kind", json!("unknown")), "cards[0].kind"),
        (with(1, "text", json!("={goal}")), "cards[1].text"),
        (with(1, "text", json!("={other}")), "cards[1].text"),
        // Neither a number nor a name is kept out of its place.
        (with(1, "total", json!(100)), "cards[1].total"),
        (with(0, "id", json!("a\u{0}")), "cards[0].id"),
    ] {
        let (status, answer) = call(&router, &session, "POST", URI, body).await;
        assert_eq!(
            (status, &answer["error"]["field"]),
            (422, &json!(field)),
            "{answer}"
        );
    }
    let mut large = named("Painel");
    large["cards"][0]["title"] = json!("a".repeat(130 * 1024));
    let (status, _) = call(&router, &session, "POST", URI, large).await;
    assert_eq!(status, 422);
    assert_eq!(names(&pool).await.len(), 3);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_dashboards_wait_for_who_gives_up_closing_the_account_and_go_when_it_is_erased(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &ana, bia.workspace_id).await;
    join_too(&pool, &bia, ana.workspace_id).await;
    for (person, accounts) in [
        (
            &ana,
            [
                (ana.workspace_id, "1 Ana"),
                (bia.workspace_id, "2 Ana na Bia"),
            ],
        ),
        (
            &bia,
            [
                (ana.workspace_id, "3 Bia na Ana"),
                (bia.workspace_id, "4 Bia"),
            ],
        ),
    ] {
        let session = person.sign_in(&router).await;
        for (account, name) in accounts {
            use_account(&router, &session, account).await;
            made(&router, &session, name).await;
        }
    }
    let all = names(&pool).await;
    let context = || dashboard_members::context(&app);
    let step = |step: &str| script(step, &ana, ASKED);

    run_script(&pool, step("close")).await.unwrap();
    let in_59_days = clock::now() + Duration::days(59);
    let erased = dashboards::erase_of_who_left(context(), in_59_days).await;
    assert_eq!(erased.unwrap(), 0);
    run_script(&pool, step("reopen")).await.unwrap();
    assert_eq!(names(&pool).await, all);
    let session = ana.sign_in(&router).await;
    use_account(&router, &session, ana.workspace_id).await;
    let (_, list) = get_as(&router, &session, URI).await;
    assert_eq!(list["data"][0]["name"], "1 Ana");

    sqlx::query("UPDATE kernel.outbox SET processed_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    // Everybody's in her account, and hers in the account of another.
    run_script(&pool, step("close")).await.unwrap();
    run_script(&pool, step("erase")).await.unwrap();
    assert_eq!(names(&pool).await, ["4 Bia"]);

    let left = "UPDATE auth.members SET deleted_at = now() WHERE user_id = $1";
    sqlx::query(left)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let in_61_days = clock::now() + Duration::days(61);
    let erased = dashboards::erase_of_who_left(context(), in_61_days).await;
    assert_eq!(erased.unwrap(), 1);
    app.close().await;
}
