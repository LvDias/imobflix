use super::*;

#[sqlx::test(migrations = "./migrations")]
async fn an_invitation_stops_working_when_who_sent_it_is_demoted_or_removed(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        broker_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    let path = format!("/members/{broker_b_member}");
    let change = |method, body| api.call(method, &path, Some(owner_b), None, body);
    api.invite(owner_b, "da-dona@example.com", "broker").await;

    let as_broker = json!({ "role": "broker", "finance_granted": false });
    let as_admin = json!({ "role": "admin", "finance_granted": false });
    for (method, body) in [
        (
            Method::PATCH,
            json!({ "role": "broker", "shown": as_admin }),
        ),
        (Method::DELETE, Value::Null),
    ] {
        let promoted = change(
            Method::PATCH,
            json!({ "role": "admin", "shown": as_broker }),
        )
        .await;
        assert_eq!(promoted.status, StatusCode::OK);
        let sent = api.invite(broker_b, "nova@example.com", "admin").await;
        assert_eq!(sent.status, StatusCode::CREATED);
        assert_eq!(
            api.open_last_invitation(None).await.1.status,
            StatusCode::OK
        );

        assert_eq!(change(method, body).await.status, StatusCode::OK);

        let opened = api.open_last_invitation(None).await.1;
        assert_eq!(opened.status, StatusCode::NOT_FOUND);
        let pending = api.get("/invitations", owner_b).await.body;
        assert_eq!(pending["meta"]["total"], 1);
        assert_eq!(pending["data"][0]["email"], "da-dona@example.com");
    }
}
