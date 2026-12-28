use std::time::Duration;

use super::super::catalogue_operation::block;
use super::super::property_authorizations::give;
use super::super::property_files::PDF;
use super::super::property_owners::{contact, set_owners};
use super::super::uploads::upload;
use super::super::*;
use super::scene::{Account, Five, Scene, creci_of, ended};

/// What is done, and undone right after it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Change {
    SuspendsTheCaptor,
    SuspendsTheAsker,
    BlocksTheCaptor,
    BlocksTheAsker,
    /// The other one stays, and has to be confirmed.
    AnotherAuthorization,
    AnotherAuthorizationAndTheFirstAgain,
    /// It has no way back.
    AnotherFile,
    NumberOfTheStreet,
    AnOwner,
    ChosenOnes,
    EveryoneAndChosenOnes,
}

use Change::*;

impl Change {
    fn cause(self) -> &'static str {
        match self {
            SuspendsTheCaptor | SuspendsTheAsker | BlocksTheCaptor | BlocksTheAsker => {
                "participation"
            }
            AnotherAuthorization | AnotherAuthorizationAndTheFirstAgain | AnotherFile | AnOwner => {
                "authorization_or_owner"
            }
            NumberOfTheStreet => "address",
            ChosenOnes | EveryoneAndChosenOnes => "audience",
        }
    }

    /// Eva, who was not the one of the change.
    fn leaves_the_other_reader(self) -> bool {
        matches!(
            self,
            SuspendsTheAsker | BlocksTheAsker | ChosenOnes | EveryoneAndChosenOnes
        )
    }

    fn is_confirmed_again(self) -> bool {
        matches!(self, AnotherAuthorization | AnotherFile)
    }

    fn readers(self, five: &Five) -> Option<Value> {
        let chosen = json!([creci_of(five.bruno.creci), creci_of(five.eva.creci)]);
        (self != EveryoneAndChosenOnes).then_some(chosen)
    }

    async fn make(self, scene: &Scene, five: &Five, property_id: Uuid, owner: &str) {
        let (ana, router) = (&five.ana, scene.router());
        let id = property_id.to_string();
        let of_property = format!("/api/properties/{id}/authorizations");
        match self {
            SuspendsTheCaptor => suspend_and_lift(scene, ana).await,
            SuspendsTheAsker => suspend_and_lift(scene, &five.bruno).await,
            BlocksTheCaptor => block_and_lift(scene, ana).await,
            BlocksTheAsker => block_and_lift(scene, &five.bruno).await,
            AnotherAuthorization => {
                give(&router, &ana.session, &id, &[owner]).await;
            }
            AnotherAuthorizationAndTheFirstAgain => {
                let given = give(&router, &ana.session, &id, &[owner]).await;
                let uri = format!("{of_property}/{}", given["id"].as_str().unwrap());
                let terms = json!({ "purpose": "sale", "signer_ids": [owner], "given_to": "Corretora Inventada",
                    "is_exclusive": false, "starts_on": "2025-01-01", "has_no_end": true });
                let body = json!({ "version": given["version"], "terms": terms });
                let (status, saved) = call(&router, &ana.session, "PUT", &uri, body).await;
                assert_eq!(status, 200, "{saved}");
            }
            AnotherFile => {
                let (_, all) = get_as(&router, &ana.session, &of_property).await;
                let current = &all["data"][0];
                let uri = format!(
                    "{of_property}/{}/file?version={}&replaces_file=true",
                    current["id"].as_str().unwrap(),
                    current["version"]
                );
                let sent = upload(&router, &ana.session, ("POST", &uri), PDF.to_vec()).await;
                assert_eq!(sent.0, 200, "{}", sent.1);
            }
            NumberOfTheStreet => {
                for number in ["78", "77"] {
                    let change = json!({ "number": number });
                    scene.change(ana, property_id, change).await;
                }
            }
            AnOwner => {
                let nobody: &[&str] = &[];
                for owners in [nobody, &[owner]] {
                    let version = scene.version(ana, property_id).await;
                    let set = set_owners(&router, &ana.session, &id, (version, owners)).await;
                    assert_eq!(set.0, 200, "{}", set.1);
                }
            }
            ChosenOnes | EveryoneAndChosenOnes => {
                let without_bruno = Some(json!([creci_of(five.eva.creci)]));
                for readers in [without_bruno, self.readers(five)] {
                    let (status, saved) = scene.save(ana, property_id, readers).await;
                    assert_eq!(status, 200, "{saved}");
                }
            }
        }
    }
}

/// As the two steps of `docs/ops/suspend-account.sql`.
async fn suspend_and_lift(scene: &Scene, account: &Account) {
    let id = account.person.workspace_id;
    for step in [
        "suspended_at = now(), access_epoch = access_epoch + 1",
        "suspended_at = NULL",
    ] {
        let sql = format!("UPDATE auth.workspaces SET {step} WHERE id = '{id}'");
        scene.run(&sql).await;
    }
}

/// By the script that our team runs.
async fn block_and_lift(scene: &Scene, account: &Account) {
    let id = account.person.workspace_id.to_string();
    for (step, said) in [("block", "blocked now"), ("lift", "lifted now")] {
        assert_eq!(block(&scene.pool, step, &id).await.unwrap(), said);
    }
}

/// Criterion 53, "at once": done and undone before the next request, with the routine and the consumers stopped.
#[sqlx::test(migrations = false)]
async fn what_is_done_and_undone_still_ends_a_release_and_a_request_at_once(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let five = scene.five().await;
    let Five {
        ana, bruno, eva, ..
    } = &five;
    let property_id = scene.property(ana, json!({})).await;
    let router = scene.router();
    let owner = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let owner = contact(&router, &ana.session, owner).await;
    let version = scene.version(ana, property_id).await;
    let id = property_id.to_string();
    let set = set_owners(&router, &ana.session, &id, (version, &[&owner])).await;
    assert_eq!(set.0, 200, "{}", set.1);

    for change in [
        SuspendsTheCaptor,
        SuspendsTheAsker,
        BlocksTheCaptor,
        BlocksTheAsker,
        AnotherAuthorization,
        AnotherAuthorizationAndTheFirstAgain,
        AnotherFile,
        NumberOfTheStreet,
        AnOwner,
        ChosenOnes,
        EveryoneAndChosenOnes,
    ] {
        for was_released in [true, false] {
            let what = format!("{change:?}, released: {was_released}");
            scene.forget_the_limits().await;
            scene.forget_the_requests().await;
            let readers = change.readers(&five);
            let (status, saved) = scene.save(ana, property_id, readers.clone()).await;
            assert_eq!(status, 200, "{what}: {saved}");
            let offer_id: Uuid = saved["data"]["offer_id"].as_str().unwrap().parse().unwrap();
            let of_eva = scene.released(ana, eva, offer_id).await;

            let (status, asked) = scene.ask(bruno, offer_id).await;
            assert_eq!(status, 201, "{what}: {asked}");
            let before = asked["data"]["id"].as_str().unwrap();
            if was_released {
                let (status, released) = scene.release(ana, &asked["data"]).await;
                assert_eq!(status, 200, "{what}: {released}");
                assert_eq!(scene.open(bruno, before).await.0, 200, "{what}");
            }
            change.make(&scene, &five, property_id, &owner).await;

            let status = if was_released {
                assert_eq!(scene.open(bruno, before).await.0, 404, "{what}");
                "ended"
            } else {
                let (status, answer) = scene.release(ana, &asked["data"]).await;
                assert_eq!(status, 409, "{what}: {answer}");
                "cancelled"
            };
            let stays = change.leaves_the_other_reader();
            let expected = if stays { 200 } else { 404 };
            assert_eq!(scene.open(eva, &of_eva).await.0, expected, "{what}");
            if change.is_confirmed_again() {
                assert_eq!(scene.ask(bruno, offer_id).await.0, 404, "{what}");
                let (status, saved) = scene.save(ana, property_id, readers).await;
                assert_eq!(status, 200, "{what}: {saved}");
                assert_eq!(scene.open(bruno, before).await.0, 404, "{what}");
            }
            let after = scene.released(ana, bruno, offer_id).await;
            assert_eq!(scene.open(bruno, &after).await.0, 200, "{what}");

            // The events that come late, and the routine, change neither the cause nor the new release.
            dispatch_all(&scene.app).await;
            ::catalogue::end_requests(&scene.context()).await.unwrap();
            let state = scene.state_of(before).await;
            assert_eq!(state, ended(status, change.cause()), "{what}");
            let state = scene.state_of(&after).await;
            assert_eq!(state, ("released".into(), None), "{what}");
        }
    }
    scene.app.close().await;
}

async fn take_out(scene: &Scene, owner: &Account, property_id: Uuid) {
    let uri = format!("/api/catalogue/desk/{property_id}");
    let router = scene.router();
    let (_, draft) = get_as(&router, &owner.session, &uri).await;
    let uri = format!("{uri}?version={}", draft["data"]["version"]);
    let (status, taken) = call(&router, &owner.session, "DELETE", &uri, json!({})).await;
    assert_eq!(status, 200, "{taken}");
}

async fn wait_for_a_blocked_query(pool: &PgPool) {
    let sql = "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
         WHERE datname = current_database() AND wait_event_type = 'Lock')";
    for _ in 0..500 {
        let blocked: bool = sqlx::query_scalar(sql).fetch_one(pool).await.unwrap();
        if blocked {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no query waited for a lock");
}

/// Criterion 52.
#[sqlx::test(migrations = false)]
async fn an_offer_closed_while_its_address_is_released_never_opens(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer = scene.offer(&ana, json!({}), None).await;
    let property_id = offer.property_id;

    // The offer closes when the release already passed the door and waits for the request.
    let (_, asked) = scene.ask(&bruno, offer.offer_id).await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM catalogue.address_requests FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    let closing = async {
        wait_for_a_blocked_query(&pool).await;
        take_out(&scene, &ana, property_id).await;
        held.rollback().await.unwrap();
    };
    let (released, ()) = tokio::join!(scene.release(&ana, &asked["data"]), closing);
    assert_eq!(released.0, 409, "{}", released.1);
    let id = asked["data"]["id"].as_str().unwrap();
    assert_eq!(scene.state_of(id).await, ended("cancelled", "offer_closed"));
    assert_eq!(scene.open(&bruno, id).await.0, 404);
    dispatch_all(&scene.app).await;

    // Whatever the order.
    for _ in 0..5 {
        let (status, saved) = scene.save(&ana, property_id, None).await;
        assert_eq!(status, 200, "{saved}");
        let offer_id: Uuid = saved["data"]["offer_id"].as_str().unwrap().parse().unwrap();
        let (status, asked) = scene.ask(&bruno, offer_id).await;
        assert_eq!(status, 201, "{asked}");
        let (released, ()) = tokio::join!(
            scene.release(&ana, &asked["data"]),
            take_out(&scene, &ana, property_id)
        );
        assert!([200, 409].contains(&released.0), "{}", released.1);
        let id = asked["data"]["id"].as_str().unwrap();
        assert_eq!(scene.open(&bruno, id).await.0, 404);
        dispatch_all(&scene.app).await;
        let was_released = released.0 == 200;
        let status = if was_released { "ended" } else { "cancelled" };
        assert_eq!(scene.state_of(id).await, ended(status, "offer_closed"));
    }
    scene.app.close().await;
}
