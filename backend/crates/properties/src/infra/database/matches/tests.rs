use super::*;
use crate::test_support::{actor, migrated};

/// 2,000 properties of the account, among 20,000 of others.
#[sqlx::test(migrations = false)]
async fn the_properties_of_a_city_are_found_by_an_index_of_the_account(pool: PgPool) {
    migrated(&pool).await;
    let ana = actor(Uuid::now_v7(), &[]);
    let sql = "INSERT INTO properties.properties (id, workspace_id, action_id, code_number, \
               registered_by_member_id, purpose, category, status, title, title_is_manual, sale_price_cents, \
               bedrooms, guarantees, state, city, district, reference_points, version, created_at, updated_at) \
               SELECT gen_random_uuid(), account, gen_random_uuid(), 100 + n, account, 'sale', 'house', 'available', \
               'Casa ' || n, true, 100, 1 + n % 4, '{}', 'GO', 'Cidade ' || n % 100, 'Centro', '{}', 1, now(), \
               now() - make_interval(mins => n) \
               FROM (SELECT CASE k WHEN 0 THEN $1 ELSE gen_random_uuid() END AS account \
               FROM generate_series(0, 10) k OFFSET 0) accounts CROSS JOIN generate_series(1, 2000) n";
    let filled = sqlx::query(sql).bind(ana.workspace_id()).execute(&pool);
    assert_eq!(filled.await.unwrap().rows_affected(), 22_000);
    let analyze = sqlx::raw_sql("ANALYZE properties.properties");
    analyze.execute(&pool).await.unwrap();

    let wanted = WantedProperty {
        state: Some("GO".into()),
        city: Some("cidade 7".into()),
        ..Default::default()
    };
    let page = PageRequest::default();
    let (_, total) = wanted_properties(&pool, &ana, &wanted, page).await.unwrap();
    assert_eq!(total, 20);

    let seen = Scope::from(&ana).seen(Access::Overview);
    let explained = format!("EXPLAIN SELECT count(*) {}", found());
    let plan: Vec<String> =
        bind_wanted!(sqlx::query_scalar(AssertSqlSafe(explained)), seen, wanted)
            .fetch_all(&pool)
            .await
            .unwrap();
    let plan = plan.join("\n");
    assert!(!plan.contains("Seq Scan on properties"), "{plan}");
    assert!(plan.contains("workspace_id ="), "{plan}");
}
