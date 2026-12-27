use super::*;

const GUIDE: &str = include_str!("../../../../docs/ops/creci-check.md");

#[sqlx::test(migrations = false)]
async fn the_guide_shows_what_each_person_of_the_team_opened(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await.user_id;
    let team = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO auth.creci_case_views (id, user_id, team_user_id, what, session_id, occurred_at) \
         SELECT gen_random_uuid(), CASE WHEN found THEN $1 END, $2, what, $2, now() - days * interval '1 day' \
         FROM (VALUES (true, 'case', 0), (true, 'case', 30), (true, 'case', 32), (true, 'search', 1), \
         (false, 'search', 1)) AS opened (found, what, days)",
    )
    .bind(ana)
    .bind(team)
    .execute(&pool)
    .await
    .unwrap();
    let blocks = GUIDE.split("<<'SQL'\n").skip(1);
    let blocks = blocks.map(|rest| rest.split("\nSQL\n").next().unwrap());
    let mut blocks = blocks.filter(|block| block.contains("auth.creci_case_views"));

    let shown: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(blocks.next().unwrap())
        .fetch_all(&pool)
        .await
        .unwrap();

    let line = |opened: &str, times, people| (team, opened.to_string(), times, people);
    let expected = [
        line("case", 2, 1),
        line("nobody", 1, 0),
        line("search", 1, 1),
    ];
    assert_eq!(shown, expected);
    assert!(blocks.next().is_none());
}
