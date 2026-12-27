use std::time::Duration;

use sqlx::{Postgres, Transaction};

use super::super::*;
use super::scene::{Account, Scene, ended};
use crate::catalogue_start::{LIMIT, after_the_first_round};
use crate::photo_space::OperatorAlert;

/// Until it is dropped, no round of the routine reads a request.
async fn hold_the_requests(pool: &PgPool) -> Transaction<'static, Postgres> {
    let mut held = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE catalogue.address_requests IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *held)
        .await
        .unwrap();
    held
}

/// Released to who left the list of accounts while the API was down.
async fn no_longer_valid(
    scene: &mut Scene,
    captor: &Account,
    asker: &Account,
    offer_id: Uuid,
) -> String {
    let request = scene.released(captor, asker, offer_id).await;
    let id = asker.person.workspace_id;
    scene.switches.accounts.remove(&id).unwrap();
    request
}

/// Criterion 29: what the first round does not end never opens, and only the catalogue waits for it.
#[sqlx::test(migrations = false)]
async fn the_first_round_comes_before_the_first_answer_or_the_catalogue_stays_off(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer_id = scene.offer(&ana, json!({}), None).await.offer_id;
    let of_bruno = scene.switches.accounts[&bruno.person.workspace_id].clone();
    let email = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(pool.clone(), email.clone(), Arc::default());
    let alert = Arc::new(OperatorAlert {
        to: auth::Email::parse("alerta@example.com").ok(),
        email_gateway: email.clone(),
        rate_limiter: auth.rate_limiter(),
    });
    let gone = ended("ended", "participation");

    // Off: the API does not wait, and the round goes on behind it.
    let request = no_longer_valid(&mut scene, &ana, &bruno, offer_id).await;
    let held = hold_the_requests(&pool).await;
    scene.switches.is_enabled = false;
    let started = after_the_first_round(scene.context(), LIMIT, &alert);
    let started = tokio::time::timeout(LIMIT / 3, started).await;
    assert!(!started.unwrap().switches.is_enabled);
    held.rollback().await.unwrap();
    for _ in 0..500 {
        if scene.state_of(&request).await == gone {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(scene.state_of(&request).await, gone);

    // On: it is already ended when the API begins to answer.
    scene.switches.is_enabled = true;
    let id = bruno.person.workspace_id;
    scene.switches.accounts.insert(id, of_bruno);
    let request = no_longer_valid(&mut scene, &ana, &bruno, offer_id).await;
    let started = after_the_first_round(scene.context(), LIMIT, &alert).await;
    assert!(started.switches.is_enabled);
    assert_eq!(scene.state_of(&request).await, gone);
    assert!(email.sent().is_empty());

    // Too long, and then a database that does not answer: off, and the operation is told once.
    let held = hold_the_requests(&pool).await;
    let short = Duration::from_millis(200);
    let started = after_the_first_round(scene.context(), short, &alert).await;
    assert!(!started.switches.is_enabled);
    held.rollback().await.unwrap();
    for _ in 0..500 {
        if !email.sent().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let context = scene.context();
    scene.app.close().await;
    let started = after_the_first_round(context, LIMIT, &alert).await;
    assert!(!started.switches.is_enabled);
    alert.catalogue_stays_off().await.unwrap();
    let sent = email.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].subject,
        "O catálogo entre corretores ficou desligado"
    );
}
