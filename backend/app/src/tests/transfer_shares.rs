//! The percentage of each landlord, from the rental to the transfer that a month proposes for each one.

use super::agency_property_people::{Team, refused, terms};
use super::deal_properties::read;
use super::properties::configured;
use super::property_owners::{contact, set_owners};
use super::property_rentals::{Ready, anonymize, ended_rental, ready, registered};
use super::rental_fees::through_the_broker;
use super::rental_money::managed;
use super::*;

const THIRDS: [&str; 3] = ["33.3334", "33.3333", "33.3333"];

struct Scene {
    app: PgPool,
    router: Router,
    session: String,
    ready: Ready,
    /// In the order of the cents that are left.
    landlords: [String; 3],
}

impl Scene {
    /// A property of three people, still without a rental.
    async fn new(pool: &PgPool) -> Self {
        let app = app_role_pool(pool).await;
        let router = router(app.clone());
        let session = Person::ana(pool).await.sign_in(&router).await;
        let mut ready = ready(&router, &session).await;
        let person = |name: &str| json!({ "name": name, "whatsapp": "62900000007" });
        let bia = contact(&router, &session, person("Bia Inventada")).await;
        let caio = contact(&router, &session, person("Caio Inventado")).await;
        let mut landlords = [ready.rui.clone(), bia, caio];
        landlords.sort();
        let property = ready.rentals.split('/').nth(3).unwrap().to_owned();
        let owners = landlords.each_ref().map(String::as_str);
        let owned = set_owners(&router, &session, &property, (2, &owners)).await;
        assert_eq!(owned.0, 200, "{}", owned.1);
        ready.registration["property_version"] = json!(3);
        ready.registration["terms"]["landlord_ids"] = json!(landlords);
        Self {
            app,
            router,
            session,
            ready,
            landlords,
        }
    }

    /// From 16/01/2026, with a fee of 10%: January is worth 1.290,32, and 1.161,29 of it is of the landlords.
    async fn rent(&self, shares: Value) -> Rental<'_> {
        let changes = json!({ "starts_on": "2026-01-16", "management": through_the_broker(),
            "landlord_shares": shares });
        let (uri, terms) = registered(&self.router, &self.session, &self.ready, changes).await;
        let control =
            json!({ "rental_version": 1, "first_month": "2026-01", "charged_month": "previous" });
        let control_uri = format!("{uri}/month-control");
        let saved = call(&self.router, &self.session, "PUT", &control_uri, control).await;
        assert_eq!(saved.0, 200, "{}", saved.1);
        let router = self.router.clone();
        Rental {
            scene: self,
            router,
            uri,
            terms,
        }
    }
}

struct Rental<'a> {
    scene: &'a Scene,
    router: Router,
    uri: String,
    terms: Value,
}

impl Rental<'_> {
    async fn now(&self) -> Value {
        let listed = read(&self.router, &self.scene.session, &self.scene.ready.rentals).await;
        listed["data"][0].clone()
    }

    /// Of each landlord, as the contract shows them.
    async fn shares(&self) -> Vec<Value> {
        let rental = self.now().await;
        let landlords = rental["landlords"].as_array().unwrap().iter();
        let mut shares: Vec<_> = landlords
            .map(|one| (one["contact_id"].to_string(), one["share"].clone()))
            .collect();
        shares.sort_by(|one, other| one.0.cmp(&other.0));
        shares.into_iter().map(|(_, share)| share).collect()
    }

    async fn correct(&self, changes: Value) -> (u16, Value) {
        let mut terms = self.terms.clone();
        terms.as_object_mut().unwrap().remove("landlord_shares");
        for (field, value) in changes.as_object().unwrap() {
            terms[field] = value.clone();
        }
        let body = json!({ "version": self.now().await["version"], "terms": terms });
        call(&self.router, &self.scene.session, "PUT", &self.uri, body).await
    }

    async fn month(&self) -> Value {
        let uri = format!("{}/months/2026-01", self.uri);
        read(&self.router, &self.scene.session, &uri).await["data"].clone()
    }

    /// What is proposed for each landlord, in the order of the cents that are left.
    async fn proposed(&self) -> Vec<Value> {
        let month = self.month().await;
        let landlords = month["landlords"].as_array().unwrap().iter();
        let mut proposed: Vec<_> = landlords
            .map(|one| (one["contact_id"].to_string(), one["proposed_cents"].clone()))
            .collect();
        proposed.sort_by(|one, other| one.0.cmp(&other.0));
        proposed.into_iter().map(|(_, cents)| cents).collect()
    }

    async fn record(&self, record: Value) {
        let month = self.month().await;
        let body = json!({ "action_id": Uuid::now_v7(), "rental_version": month["rental_version"],
            "month_version": month["version"], "record": record });
        let uri = format!("{}/months/2026-01/records", self.uri);
        let saved = call(&self.router, &self.scene.session, "POST", &uri, body).await;
        assert_eq!(saved.0, 200, "{}", saved.1);
    }

    async fn receive(&self) {
        self.record(
            json!({ "kind": "receipt", "on": "2026-02-05", "amount_cents": 129_032,
            "late_charges_cents": 0 }),
        )
        .await;
    }

    async fn transfer(&self, to: &str, amount_cents: i64) {
        self.record(
            json!({ "kind": "transfer", "on": "2026-02-05", "amount_cents": amount_cents,
            "contact_id": to }),
        )
        .await;
    }
}

fn nothing(count: usize) -> Vec<Value> {
    vec![Value::Null; count]
}

#[sqlx::test(migrations = false)]
async fn each_transfer_is_proposed_by_the_percentages_and_a_change_leaves_the_past_alone(
    pool: PgPool,
) {
    let scene = Scene::new(&pool).await;
    let rental = scene.rent(json!(THIRDS)).await;
    assert_eq!(rental.shares().await, THIRDS.map(|share| json!(share)));
    assert_eq!(rental.proposed().await, [0, 0, 0]);
    rental.receive().await;
    assert_eq!(rental.month().await["to_transfer_cents"], 116_129);
    assert_eq!(rental.proposed().await, [38_710, 38_710, 38_709]);

    // Another amount is taken, and the rest of it is still of the same person.
    rental.transfer(&scene.landlords[0], 10_000).await;
    assert_eq!(rental.proposed().await, [28_710, 38_710, 38_709]);

    let changed = rental
        .correct(json!({ "landlord_shares": ["50", "25", "25"] }))
        .await;
    assert_eq!(changed.0, 200, "{}", changed.1);
    let month = rental.month().await;
    assert_eq!(month["have_shares_changed"], true);
    assert_eq!(month["transferred_cents"], 10_000);
    assert_eq!(rental.proposed().await, nothing(3));

    let changes = format!("{}/changes", rental.uri);
    let changes = read(&scene.router, &scene.session, &changes).await;
    assert_eq!(changes["data"][0]["fields"], json!(["landlord_shares"]));
    dispatch_all(&scene.app).await;
    let audited: Vec<String> = sqlx::query_scalar("SELECT changes::text FROM audit.records")
        .fetch_all(&pool)
        .await
        .unwrap();
    let said = audited.iter().filter(|one| one.contains("landlord_shares"));
    assert_eq!(said.count(), 1);
    assert!(!audited.iter().any(|one| one.contains("33.33")));

    // Without the transfer, the month follows the percentages of now.
    let record: Uuid = sqlx::query_scalar(
        "SELECT id FROM properties.rental_month_records WHERE kind = 'transfer'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let uri = format!(
        "{}/months/2026-01/records/{record}?rental_version={}&month_version={}",
        rental.uri, month["rental_version"], month["version"]
    );
    let removed = call(&scene.router, &scene.session, "DELETE", &uri, Value::Null).await;
    assert_eq!(removed.0, 200, "{}", removed.1);
    assert_eq!(removed.1["data"].get("have_shares_changed"), None);
    assert_eq!(rental.proposed().await, [58_065, 29_032, 29_032]);
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_percentages_are_of_the_landlords_of_now_or_there_are_none(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let rental = scene.rent(json!(THIRDS)).await;
    let saved = THIRDS.map(|share| json!(share)).to_vec();
    let direct = json!({ "rent_receiver": "landlord", "fee_cents": null, "fee_percentage": null,
        "fee_base": null, "transfer_day": null });
    for wrong in [
        json!({ "landlord_shares": ["50", "30", "10"] }),
        json!({ "landlord_shares": ["50", "50"] }),
        json!({ "landlord_shares": ["50", "50", "-0.0001"] }),
        json!({ "landlord_shares": ["50", "50", "meia"] }),
        json!({ "landlord_shares": THIRDS, "management": direct }),
        json!({ "landlord_shares": THIRDS, "management": null }),
    ] {
        refused(&rental.correct(wrong).await, 422, "landlord_shares");
    }
    let off_by_ten = json!({ "landlord_shares": ["50", "30", "10"] });
    let message = rental.correct(off_by_ten).await.1["error"]["message"].clone();
    assert_eq!(
        message,
        "As porcentagens precisam somar 100%. Agora somam 90%."
    );
    assert_eq!(rental.shares().await, saved);

    // Who says nothing of them keeps them, in any order of the same landlords.
    let [first, second, third] = &scene.landlords;
    let turned = json!({ "due_day": 7, "landlord_ids": [third, second, first] });
    assert_eq!(rental.correct(turned).await.0, 200);
    assert_eq!(rental.shares().await, saved);

    // One landlord leaves.
    let two = json!({ "landlord_ids": [first, second] });
    assert_eq!(rental.correct(two).await.0, 200);
    assert_eq!(rental.shares().await, nothing(2));
    let two = json!({ "landlord_ids": [second, first], "landlord_shares": ["100", "0"] });
    assert_eq!(rental.correct(two).await.0, 200);
    assert_eq!(rental.shares().await, ["0", "100"]);
    // The other one comes back.
    assert_eq!(rental.correct(json!({})).await.0, 200);
    assert_eq!(rental.shares().await, nothing(3));

    let again = json!({ "landlord_shares": THIRDS });
    assert_eq!(rental.correct(again.clone()).await.0, 200);
    let emptied = rental.correct(json!({ "landlord_shares": [] })).await;
    assert_eq!(emptied.0, 200, "{}", emptied.1);
    assert_eq!(rental.shares().await, nothing(3));
    rental.receive().await;
    assert_eq!(rental.proposed().await, nothing(3));
    assert_eq!(rental.month().await.get("have_shares_changed"), None);

    // The tenant pays the landlords: there is no transfer to divide.
    assert_eq!(rental.correct(again).await.0, 200);
    let direct = rental.correct(json!({ "management": direct })).await;
    assert_eq!(direct.0, 200, "{}", direct.1);
    assert_eq!(rental.shares().await, nothing(3));
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn with_the_switch_off_nothing_shows_or_is_taken_and_what_was_saved_stays(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let mut rental = scene.rent(json!(THIRDS)).await;
    rental.receive().await;
    let on = scene.router.clone();
    let (_, me) = get_as(&on, &scene.session, "/api/me").await;
    assert_eq!(me["data"]["transfer_shares_enabled"], true);

    let config = AuthConfig {
        transfer_shares_enabled: false,
        ..auth_config()
    };
    rental.router = configured(&scene.app, config);
    let (_, me) = get_as(&rental.router, &scene.session, "/api/me").await;
    assert_eq!(me["data"].get("transfer_shares_enabled"), None);
    assert_eq!(rental.shares().await, nothing(3));
    assert_eq!(rental.proposed().await, nothing(3));
    for sent in [json!(THIRDS), json!([])] {
        let sent = rental.correct(json!({ "landlord_shares": sent })).await;
        refused(&sent, 422, "landlord_shares");
    }
    let changed = rental.correct(json!({ "due_day": 7 })).await;
    assert_eq!(changed.0, 200, "{}", changed.1);

    rental.router = on;
    assert_eq!(rental.shares().await, THIRDS.map(|share| json!(share)));
    assert_eq!(rental.proposed().await, [38_710, 38_710, 38_709]);

    let config = AuthConfig {
        rental_months_enabled: false,
        ..auth_config()
    };
    rental.router = configured(&scene.app, config);
    let (_, me) = get_as(&rental.router, &scene.session, "/api/me").await;
    assert_eq!(me["data"].get("transfer_shares_enabled"), None);
    assert_eq!(rental.shares().await, nothing(3));
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn two_landlords_who_are_one_person_add_their_percentages(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let rental = scene.rent(json!(["50", "30", "20"])).await;
    rental.receive().await;
    let [_, kept, other] = &scene.landlords;
    rental.transfer(other, 10_000).await;
    let merge = json!({ "version": 1, "other_id": other, "other_version": 1 });
    let uri = format!("/api/contacts/{kept}/merge");
    let merged = call(&scene.router, &scene.session, "POST", &uri, merge).await;
    assert_eq!(merged.0, 200, "{}", merged.1);
    assert_eq!(rental.shares().await, ["50", "50"]);
    // Together they still have the part of both, less what one of them received.
    assert_eq!(rental.proposed().await, [58_065, 48_064]);
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn each_landlord_exports_only_their_percentage_and_takes_it_when_erased(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let mut changes = managed();
    changes["landlord_shares"] = json!(["50", "30", "20"]);
    let (router, session) = (&scene.router, &scene.session);
    ended_rental(router, session, &scene.ready, changes, "2020-06-01").await;
    let export = async |id: &str| {
        let uri = format!("/api/contacts/{id}/exports");
        let (status, export) = call(router, session, "POST", &uri, Value::Null).await;
        assert_eq!(status, 200, "{export}");
        export["data"]["rentals"][0].clone()
    };
    for (id, share) in scene.landlords.iter().zip(["50", "30", "20"]) {
        let rental = export(id).await;
        assert_eq!(rental["landlord"]["transfer_percentage"], share);
    }
    let of_the_tenant = export(&scene.ready.lia).await;
    assert!(!of_the_tenant.to_string().contains("transfer_percentage"));

    let erased = anonymize(router, session, &scene.ready.rui, "Rui Inventado").await;
    assert_eq!(erased.0, 204, "{}", erased.1);
    let left: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT share::text FROM properties.rental_parties WHERE role = 'landlord'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(left.len(), 2);
    // What was saved for the others is still theirs, although the rental has no percentages any more.
    for (id, share) in scene.landlords.iter().zip(["50", "30", "20"]) {
        if *id != scene.ready.rui {
            let rental = export(id).await;
            assert_eq!(rental["landlord"]["transfer_percentage"], share);
        }
    }
    let listed = read(router, session, &scene.ready.rentals).await;
    assert!(!listed.to_string().contains("share"), "{listed}");
    scene.app.close().await;
}

/// It has no months of rentals, so it has no transfer to divide.
#[sqlx::test(migrations = false)]
async fn an_agency_has_no_percentages(pool: PgPool) {
    let team = Team::new(&pool).await;
    let caio = &team.of_caio;
    let rui = team.customer(caio, "Rui do Caio").await;
    let lia = team.customer(caio, "Lia do Caio").await.to_string();
    let property = team.property("agency", team.caio_id, &[rui]).await;
    let (_, me) = get_as(&team.router, caio, "/api/me").await;
    assert_eq!(me["data"].get("transfer_shares_enabled"), None);
    let mut terms = terms(&[&rui.to_string()], &lia, 5);
    terms["management"] = through_the_broker();
    terms["landlord_shares"] = json!(["100"]);
    let sent = team.rent(caio, property, terms.clone()).await;
    refused(&sent, 422, "landlord_shares");
    terms.as_object_mut().unwrap().remove("landlord_shares");
    let rented = team.rent(caio, property, terms).await;
    assert_eq!(rented.0, 201, "{}", rented.1);
}
