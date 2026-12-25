use shared_kernel::AUDIT_RECORDED;
use time::Duration as Span;

use super::*;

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
    let gave_up = waits_since(Span::hours(9)).await.id;
    let sql = "UPDATE kernel.outbox SET processed_at = now() WHERE id = $1";
    run(sql, delivered).await;
    let sql = "UPDATE kernel.outbox SET failed_at = now() WHERE id = $1";
    run(sql, gave_up).await;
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
    for hidden in [
        "Lia",
        AUDIT_RECORDED,
        &stuck.id.to_string(),
        &stuck.workspace_id.to_string(),
    ] {
        assert!(!text.contains(hidden), "{text}");
    }
}
