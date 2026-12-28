use super::super::own_data::download;
use super::super::*;
use super::scene::{Account, Scene};

/// The file of now. The number of files of a day is of another test.
async fn copy(scene: &Scene, account: &Account) -> Value {
    scene.run("DELETE FROM auth.rate_limits").await;
    download(&scene.router(), &account.session).await.json()
}

async fn other_side(scene: &Scene, account: &Account) -> Value {
    let copy = copy(scene, account).await;
    let requests = copy["catalogue_requests"].as_array().unwrap();
    assert_eq!(requests.len(), 1, "{copy}");
    requests[0]["other_side"].clone()
}

/// Criterion 39: the file names a captor only while the screen does.
#[sqlx::test(migrations = false)]
async fn the_copy_of_the_asker_names_the_captor_only_while_the_screen_does(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer = scene.offer(&ana, json!({}), None).await;
    scene.released(&ana, &bruno, offer.offer_id).await;
    let named = json!("Ana Exemplo · CRECI GO 10.001");
    assert_eq!(other_side(&scene, &bruno).await, named);

    let id = ana.person.workspace_id;
    for (out, back) in [
        (
            format!("UPDATE auth.workspaces SET suspended_at = now() WHERE id = '{id}'"),
            format!("UPDATE auth.workspaces SET suspended_at = NULL WHERE id = '{id}'"),
        ),
        (
            format!("INSERT INTO catalogue.blocks VALUES ('{id}', now())"),
            "DELETE FROM catalogue.blocks".into(),
        ),
        (
            "UPDATE properties.properties SET status = 'sold'".into(),
            "UPDATE properties.properties SET status = 'available'".into(),
        ),
    ] {
        scene.run(&out).await;
        assert_eq!(other_side(&scene, &bruno).await, Value::Null, "{out}");
        scene.run(&back).await;
        assert_eq!(other_side(&scene, &bruno).await, named, "{back}");
    }
    scene.switches.is_enabled = false;
    assert_eq!(other_side(&scene, &bruno).await, Value::Null);
    // The captor may have to say to whom an address of an owner was given.
    let asker = json!("Bruno Inventado · CRECI GO 020002");
    assert_eq!(other_side(&scene, &ana).await, asker);
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_copy_of_the_captor_has_the_whatsapp_only_with_the_numbers_of_when_it_was_asked(
    pool: PgPool,
) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer = scene.offer(&ana, json!({}), None).await;
    scene.released(&ana, &bruno, offer.offer_id).await;
    let whatsapp = async || {
        let copy = copy(&scene, &ana).await;
        copy["catalogue_requests"][0]["asker_whatsapp"].clone()
    };
    assert!(whatsapp().await.is_string());
    let id = bruno.person.workspace_id;
    let raise =
        format!("UPDATE auth.workspaces SET access_epoch = access_epoch + 1 WHERE id = '{id}'");
    scene.run(&raise).await;
    assert_eq!(whatsapp().await, Value::Null);
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn nothing_of_an_account_that_the_person_left_is_in_the_copy(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer = scene.offer(&ana, json!({}), None).await;
    let request = scene.released(&ana, &bruno, offer.offer_id).await;
    assert_eq!(scene.open(&bruno, &request).await.0, 200);
    let sections = |copy: &Value| {
        let names = copy.as_object().unwrap().keys();
        names.filter(|name| name.starts_with("catalogue_")).count()
    };
    assert!(sections(&copy(&scene, &bruno).await) >= 2);
    let id = bruno.person.user_id;
    let leave = format!("UPDATE auth.members SET deleted_at = now() WHERE user_id = '{id}'");
    scene.run(&leave).await;
    assert_eq!(sections(&copy(&scene, &bruno).await), 0);
    scene.app.close().await;
}
