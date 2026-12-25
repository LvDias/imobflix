use super::*;

#[test]
fn the_disk_of_the_server_is_read() {
    let space = ServerDisk.space().unwrap();
    assert!(space.total_bytes > 0);
    assert!(space.free_bytes <= space.total_bytes);
}

#[sqlx::test(migrations = false)]
async fn the_operator_gets_one_email_a_day_about_the_photos_and_another_about_the_disk(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let email = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(
        pool.clone(),
        email.clone(),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let alert = |to: Option<&str>| EmailSpaceAlert {
        to: to.and_then(|to| auth::Email::parse(to).ok()),
        email_gateway: email.clone(),
        rate_limiter: auth.rate_limiter(),
    };
    let warning = SpaceWarning::Photos {
        used_bytes: 16_400_000_000,
        total_bytes: 20_000_000_000,
    };
    let disk = SpaceWarning::Disk(RoomyDisk.space().unwrap());

    alert(None).send(warning).await.unwrap();
    assert!(email.sent().is_empty());
    email.refuse(true);
    let refused = alert(Some("alerta@example.com")).send(warning).await;
    assert!(refused.is_err());
    email.refuse(false);
    for _ in 0..2 {
        for warning in [warning, disk] {
            let told = alert(Some("alerta@example.com")).send(warning).await;
            told.unwrap();
        }
    }

    let sent = email.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].to, "alerta@example.com");
    assert!(
        sent[0].text.contains("16,4 GB dos 20,0 GB"),
        "{}",
        sent[0].text
    );
    assert!(sent[1].text.contains("50,0 GB livres de 100,0 GB"));
}
