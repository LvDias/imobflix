use shared_kernel::AUDIT_RECORDED;
use time::Duration as Span;

use super::*;
use crate::dispatcher::EventConsumer;

#[sqlx::test(migrations = false)]
async fn the_operator_gets_one_email_a_day_about_an_event_that_waits_for_an_hour(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let email = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(
        pool.clone(),
        email.clone(),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let alert = OperatorAlert {
        to: auth::Email::parse("alerta@example.com").ok(),
        email_gateway: email.clone(),
        rate_limiter: auth.rate_limiter(),
    };
    let now = clock::now();
    let waits_since = async |ago: Span| {
        let payload = json!({ "name": "Lia Inventada" });
        let mut event = OutboxEvent::new(Uuid::now_v7(), AUDIT_RECORDED, payload);
        event.occurred_at = now - ago;
        let mut conn = pool.acquire().await.unwrap();
        outbox::publish(&mut conn, &event).await.unwrap();
        event
    };
    let watch = async |types: &[&str]| dispatcher::warn_if_stuck(&pool, types, &alert, now).await;
    let run = async |sql: &'static str, id: Uuid| {
        sqlx::query(sql).bind(id).execute(&pool).await.unwrap();
    };

    waits_since(Span::minutes(59)).await;
    let delivered = waits_since(Span::hours(2)).await.id;
    let sql = "UPDATE kernel.outbox SET processed_at = now() WHERE id = $1";
    run(sql, delivered).await;
    watch(&[AUDIT_RECORDED]).await.unwrap();
    assert!(email.sent().is_empty());

    let stuck = waits_since(Span::hours(1)).await;
    // Its next attempt is in the future: it waits all the same.
    let sql = "UPDATE kernel.outbox SET next_attempt_at = now() + interval '1 hour' WHERE id = $1";
    run(sql, stuck.id).await;
    // Of a type that nobody takes, it is not late.
    watch(&[DEAL_CLOSED]).await.unwrap();
    assert!(email.sent().is_empty());
    // A refused e-mail does not take the one of the day, and neither does the alert about the disk.
    email.refuse(true);
    assert!(watch(&[AUDIT_RECORDED]).await.is_err());
    email.refuse(false);
    let disk = SpaceWarning::Disk(RoomyDisk.space().unwrap());
    alert.send(disk).await.unwrap();
    for _ in 0..2 {
        watch(&[AUDIT_RECORDED]).await.unwrap();
    }

    let sent = email.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].to, "alerta@example.com");
    let text = &sent[1].text;
    assert!(text.contains("há mais de 1 hora: 1."), "{text}");
    assert!(text.contains("sem ser entregues: 0."), "{text}");
    for hidden in [
        "Lia",
        AUDIT_RECORDED,
        &stuck.id.to_string(),
        &stuck.workspace_id.to_string(),
    ] {
        assert!(!text.contains(hidden), "{text}");
    }

    // It gives up after the e-mail of the day, and the next day somebody is told.
    let sql = "UPDATE kernel.outbox SET failed_at = now() - interval '1 day' WHERE id = $1";
    run(sql, stuck.id).await;
    watch(&[AUDIT_RECORDED]).await.unwrap();
    assert_eq!(email.sent().len(), 2);
    for day in 1..=2 {
        let yesterday = "UPDATE auth.rate_limits SET hits = \
             ARRAY(SELECT hit - interval '1 day' FROM unnest(hits) AS hit)";
        sqlx::query(yesterday).execute(&pool).await.unwrap();
        watch(&[AUDIT_RECORDED]).await.unwrap();
        let sent = email.sent();
        assert_eq!(sent.len(), 2 + day);
        let text = &sent[1 + day].text;
        assert!(text.contains("há mais de 1 hora: 0."), "{text}");
        assert!(text.contains("sem ser entregues: 1."), "{text}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_command_of_the_guide_delivers_an_event_that_gave_up_only_once(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let guide = include_str!("../../../../docs/ops/gateways.md");
    let command = guide
        .lines()
        .find(|line| line.contains("UPDATE kernel.outbox"));
    let (_, sql) = command.unwrap().split_once("-c \"").unwrap();
    let sql = sql.strip_suffix('"').unwrap();
    assert!(sql.contains("<id>"));
    let workspace_id = Uuid::now_v7();
    let writer = Actor::new(Uuid::now_v7(), workspace_id, vec![], Channel::Web);
    let gave_up = async || {
        let entry = AuditEntry::new(
            &writer,
            AuditAction::Created,
            "property",
            Uuid::now_v7(),
            AuditChanges::new(),
        );
        let event = entry.into_event(workspace_id).unwrap();
        let mut conn = pool.acquire().await.unwrap();
        outbox::publish(&mut conn, &event).await.unwrap();
        sqlx::query(
            "UPDATE kernel.outbox SET failed_at = now(), attempts = $2, \
             next_attempt_at = now() + interval '1 hour' WHERE id = $1",
        )
        .bind(event.id)
        .bind(outbox::MAX_ATTEMPTS)
        .execute(&mut *conn)
        .await
        .unwrap();
        event.id
    };
    let [event_id, _other] = [gave_up().await, gave_up().await];
    let consumers = dispatcher::Consumers::new(&pool);
    let deliver = async || dispatcher::dispatch_once(&pool, &consumers).await.unwrap();
    assert_eq!(deliver().await, 0);

    // Run again on what was delivered, it changes nothing.
    for (changed, delivered) in [(1, 1), (0, 0)] {
        let sql = sqlx::AssertSqlSafe(sql.replace("<id>", &event_id.to_string()));
        let done = sqlx::query(sql).execute(&pool).await.unwrap();
        assert_eq!(done.rows_affected(), changed);
        assert_eq!(deliver().await, delivered);
    }

    let stored: Vec<Uuid> = sqlx::query_scalar("SELECT event_id FROM audit.records")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(stored, [event_id]);
}

/// Falls with the first event, and says in the panic what it carries.
struct FallsWith(Uuid);

#[async_trait::async_trait]
impl EventConsumer for FallsWith {
    async fn consume(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        assert_ne!(event.id, self.0, "{}", event.payload);
        Ok(())
    }
}

#[sqlx::test(migrations = false)]
async fn an_event_that_makes_its_consumer_fall_gives_up_alone_and_the_next_one_is_delivered(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let publish = async || {
        let payload = json!({ "name": "Lia Inventada" });
        let event = OutboxEvent::new(Uuid::now_v7(), AUDIT_RECORDED, payload);
        let mut conn = pool.acquire().await.unwrap();
        outbox::publish(&mut conn, &event).await.unwrap();
        event.id
    };
    let [falls, next] = [publish().await, publish().await];
    let consumers = dispatcher::Consumers::default().with(AUDIT_RECORDED, FallsWith(falls));
    let state = async |id: Uuid| -> (bool, i32, bool, Option<String>) {
        sqlx::query_as(
            "SELECT processed_at IS NOT NULL, attempts, failed_at IS NOT NULL, last_error FROM kernel.outbox \
             WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap()
    };

    let delivered = dispatcher::dispatch_once(&pool, &consumers).await.unwrap();
    assert_eq!(delivered, 1);
    assert_eq!(state(next).await, (true, 0, false, None));
    let (is_delivered, attempts, gave_up, error) = state(falls).await;
    assert_eq!((is_delivered, attempts, gave_up), (false, 1, false));
    let error = error.unwrap();
    assert!(
        error.contains("the consumer panicked") && !error.contains("Lia"),
        "{error}"
    );

    // It waits, as any other that fails, and gives up after the same attempts.
    assert_eq!(
        dispatcher::dispatch_once(&pool, &consumers).await.unwrap(),
        0
    );
    assert_eq!(state(falls).await.1, 1);
    for _ in 1..outbox::MAX_ATTEMPTS {
        sqlx::query("UPDATE kernel.outbox SET next_attempt_at = now() WHERE processed_at IS NULL")
            .execute(&pool)
            .await
            .unwrap();
        dispatcher::dispatch_once(&pool, &consumers).await.unwrap();
    }
    assert!(state(falls).await.2);
}
