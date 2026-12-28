//! The customers of a property in an agency, where each broker sees only their own.

use super::customer_ownership::{
    self,
    erasure_requests::{ask_to_erase, property_of},
    member_of, wait_for_locks,
};
use super::deal_properties::{read, spawn};
use super::properties::configured;
use super::property_authorizations::try_to_give;
use super::*;

pub(super) struct Team {
    pub(super) pool: PgPool,
    pub(super) router: Router,
    pub(super) agency: Uuid,
    pub(super) of_ana: String,
    pub(super) of_bia: String,
    pub(super) of_caio: String,
    pub(super) bia_id: Uuid,
    pub(super) caio_id: Uuid,
}

impl Team {
    pub(super) async fn new(pool: &PgPool) -> Self {
        let config = AuthConfig {
            agency_properties_enabled: true,
            ..auth_config()
        };
        let router = configured(&app_role_pool(pool).await, config);
        let (agency, [ana, bia, caio]) = customer_ownership::agency(pool).await;
        Self {
            pool: pool.clone(),
            agency,
            of_ana: ana.sign_in(&router).await,
            of_bia: bia.sign_in(&router).await,
            of_caio: caio.sign_in(&router).await,
            bia_id: member_of(pool, &bia).await,
            caio_id: member_of(pool, &caio).await,
            router,
        }
    }

    /// The same people and sessions on another copy of the database.
    pub(super) async fn at(&self, pool: &PgPool) -> Self {
        let config = AuthConfig {
            agency_properties_enabled: true,
            ..auth_config()
        };
        Self {
            pool: pool.clone(),
            router: configured(&app_role_pool(pool).await, config),
            agency: self.agency,
            of_ana: self.of_ana.clone(),
            of_bia: self.of_bia.clone(),
            of_caio: self.of_caio.clone(),
            bia_id: self.bia_id,
            caio_id: self.caio_id,
        }
    }

    pub(super) async fn customer(&self, session: &str, name: &str) -> Uuid {
        customer_ownership::register(&self.router, session, name, Some("me")).await
    }

    pub(super) async fn call(
        &self,
        session: &str,
        method: &str,
        uri: &str,
        body: Value,
    ) -> (u16, Value) {
        call(&self.router, session, method, uri, body).await
    }

    pub(super) async fn property(&self, side: &str, captor: Uuid, owners: &[Uuid]) -> Uuid {
        let id = property_of(&self.pool, self.agency, owners).await;
        let listed = "UPDATE properties.properties SET belongs_to = $2, captor_member_id = $3, \
                      purpose = 'sale_and_rent' WHERE id = $1";
        let listed = sqlx::query(listed).bind(id).bind(side).bind(captor);
        listed.execute(&self.pool).await.unwrap();
        id
    }

    pub(super) async fn version(&self, property: Uuid) -> i64 {
        let version = "SELECT version FROM properties.properties WHERE id = $1";
        let version = sqlx::query_scalar(version).bind(property);
        version.fetch_one(&self.pool).await.unwrap()
    }

    /// Of the only owner that Caio, who captures it, does not see.
    pub(super) async fn reference(&self, property: Uuid) -> String {
        let uri = format!("/api/properties/{property}/owners");
        let owners = read(&self.router, &self.of_caio, &uri).await["data"]["owners"].clone();
        let mut owners = owners.as_array().unwrap().iter();
        let unseen = owners.find(|owner| owner["contact_id"].is_null()).unwrap();
        unseen["reference"].as_str().unwrap().to_owned()
    }

    pub(super) async fn set_owners(
        &self,
        session: &str,
        property: Uuid,
        ids: &[&str],
    ) -> (u16, Value) {
        let body = json!({ "version": self.version(property).await, "contact_ids": ids });
        let uri = format!("/api/properties/{property}/owners");
        self.call(session, "PUT", &uri, body).await
    }

    pub(super) async fn rent(&self, session: &str, property: Uuid, terms: Value) -> (u16, Value) {
        let body = json!({ "property_version": self.version(property).await, "terms": terms });
        let key = Uuid::now_v7();
        let uri = format!("/api/properties/{property}/rentals?action_id={key}");
        self.call(session, "POST", &uri, body).await
    }

    pub(super) async fn landlords(&self) -> Vec<Uuid> {
        let landlords = "SELECT contact_id FROM properties.rental_parties WHERE role = 'landlord'";
        let landlords = sqlx::query_scalar(landlords);
        landlords.fetch_all(&self.pool).await.unwrap()
    }
}

pub(super) fn terms(landlords: &[&str], tenant: &str, due_day: u8) -> Value {
    json!({ "kind": "residential", "landlord_ids": landlords, "tenant_ids": [tenant],
        "starts_on": "2026-01-01", "has_no_end": true, "rent_cents": 250_000, "due_day": due_day })
}

/// The field, or the code of an error without one.
pub(super) fn refused(answer: &(u16, Value), status: u16, what: &str) {
    let error = &answer.1["error"];
    let found = error["field"].as_str().or(error["code"].as_str());
    assert_eq!((answer.0, found), (status, Some(what)), "{}", answer.1);
}

#[sqlx::test(migrations = false)]
async fn a_reference_finds_its_customer_only_where_the_property_names_them(pool: PgPool) {
    let team = Team::new(&pool).await;
    let caio = &team.of_caio;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(caio, "Lia do Caio").await.to_string();
    let first = team.property("agency", team.caio_id, &[rui]).await;
    let second = team.property("agency", team.caio_id, &[rui]).await;
    let (here, elsewhere) = (team.reference(first).await, team.reference(second).await);
    let (id, invented) = (rui.to_string(), Uuid::now_v7().to_string());

    // The reference of another property and the true id say no more than an invented one.
    let mut answers = Vec::new();
    for sent in [&invented, &elsewhere, &id] {
        let owners = team.set_owners(caio, first, &[&here, sent]).await;
        refused(&owners, 422, "contact_ids");
        let landlord = team.rent(caio, first, terms(&[sent], &lia, 5)).await;
        refused(&landlord, 422, "landlord_ids");
        let tenant = team.rent(caio, first, terms(&[&here], sent, 5)).await;
        refused(&tenant, 422, "tenant_ids");
        let signer = try_to_give(&team.router, caio, &first.to_string(), &[sent]).await;
        refused(&signer, 422, "signer_ids");
        answers.push([owners, landlord, tenant, signer]);
    }
    assert_eq!(answers[0], answers[1]);
    assert_eq!(answers[0], answers[2]);
    // An owner enters by it as a landlord, and in no other list.
    let tenant = team.rent(caio, first, terms(&[&lia], &here, 5)).await;
    assert!(tenant.0 == 422, "{}", tenant.1);
    assert_eq!(team.version(first).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_captor_writes_beside_a_customer_they_do_not_see(pool: PgPool) {
    let team = Team::new(&pool).await;
    let caio = &team.of_caio;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(caio, "Lia do Caio").await.to_string();
    let nina = team.customer(caio, "Nina do Caio").await.to_string();
    let first = team.property("agency", team.caio_id, &[rui]).await;
    let second = team.property("agency", team.caio_id, &[rui]).await;
    let (here, there) = (team.reference(first).await, team.reference(second).await);

    // Nobody the page does not name by id leaves without a word.
    refused(
        &team.set_owners(caio, first, &[&lia]).await,
        422,
        "contact_ids",
    );
    let (one, other) = ([here.as_str(), &lia], [lia.as_str(), &there]);
    let (one, other) = tokio::join!(
        team.set_owners(caio, first, &one),
        team.set_owners(caio, second, &other)
    );
    for saved in [&one, &other] {
        assert_eq!(saved.0, 200, "{}", saved.1);
        assert_eq!(saved.1["data"]["owners"].as_array().unwrap().len(), 2);
    }

    let given = try_to_give(&team.router, caio, &first.to_string(), &[&here]).await;
    assert_eq!(given.0, 201, "{}", given.1);
    let rented = team.rent(caio, first, terms(&[&here], &nina, 5)).await;
    assert_eq!(rented.0, 201, "{}", rented.1);
    for answer in [&one.1, &other.1, &given.1, &rented.1] {
        assert!(!answer.to_string().contains(&rui.to_string()), "{answer}");
    }
    assert_eq!(team.landlords().await, [rui]);

    let rental = rented.1["data"]["id"].as_str().unwrap();
    let rental = format!("/api/properties/{first}/rentals/{rental}");
    let correct = async |version: i64, landlords: &[&str], due_day: u8| {
        let body = json!({ "version": version, "terms": terms(landlords, &nina, due_day) });
        team.call(caio, "PUT", &rental, body).await
    };
    refused(&correct(1, &[&lia], 5).await, 422, "landlord_ids");
    let corrected = correct(1, &[&here], 10).await;
    assert_eq!(corrected.0, 200, "{}", corrected.1);
    let end = async |version: i64| {
        let body = json!({ "version": version, "ended_on": "2026-06-01" });
        team.call(caio, "POST", &format!("{rental}/ending"), body)
            .await
    };
    let undo = async |version: i64| {
        let uri = format!("{rental}/ending?version={version}");
        team.call(caio, "DELETE", &uri, Value::Null).await
    };
    for changed in [end(2).await, undo(3).await] {
        assert_eq!(changed.0, 200, "{}", changed.1);
    }
    assert_eq!(team.landlords().await, [rui]);

    // Who left with their broker is in no answer, and stays in the record.
    let left = "UPDATE customers.contacts SET transferred_at = now() WHERE id = $1";
    let left = sqlx::query(left).bind(rui).execute(&pool).await;
    left.unwrap();
    let corrected = correct(4, &[], 12).await;
    assert_eq!(corrected.0, 200, "{}", corrected.1);
    assert_eq!(team.landlords().await, [rui]);
    // A page from before the departure still has the reference.
    let late = team.rent(caio, second, terms(&[&there], &nina, 5)).await;
    refused(&late, 409, "refused");
    let message = "Este proprietário não pode entrar na locação agora. Fale com o titular ou um administrador.";
    assert_eq!(late.1["error"]["message"], message);
    assert_eq!(end(5).await.0, 200);
    refused(&undo(6).await, 409, "refused");
}

#[sqlx::test(migrations = false)]
async fn the_own_property_of_a_broker_never_names_a_customer_of_another_origin(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(&team.of_caio, "Lia do Caio").await;
    let (by_rui, by_lia) = (rui.to_string(), lia.to_string());
    let own = team.property("captor", team.bia_id, &[rui]).await;

    let owners = team.set_owners(&team.of_ana, own, &[&by_rui]).await;
    refused(&owners, 403, "forbidden");
    let tenant = team.rent(&team.of_ana, own, terms(&[&by_rui], &by_lia, 5));
    let tenant = tenant.await;
    refused(&tenant, 422, "tenant_ids");
    let message = "Este cliente não foi trazido pelo corretor deste imóvel. A locação de um imóvel de corretor só aceita clientes que ele trouxe.";
    assert_eq!(tenant.1["error"]["message"], message);
    // Bia does not see Lia, and is told only that nobody is there.
    let unseen = team.rent(&team.of_bia, own, terms(&[&by_rui], &by_lia, 5));
    let unseen = unseen.await;
    refused(&unseen, 422, "tenant_ids");
    assert_ne!(unseen.1["error"]["message"], message);

    let uri = format!("/api/contacts/{rui}/ownership-requests");
    let ask = async |who: &str| team.call(who, "POST", &uri, json!({})).await;
    for change in [
        "UPDATE properties.properties SET version = version WHERE id = $1",
        "UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = $1 WHERE id = $1",
    ] {
        let changed = sqlx::query(change).bind(own).execute(&pool).await;
        changed.unwrap();
        // The owner sees every property of a broker, and Bia hers.
        for (who, message) in [
            (
                &team.of_ana,
                "Este cliente está em um imóvel de corretor, que pode estar em Removidos. Um imóvel de corretor só aceita clientes que ele trouxe. Mude antes o lado do imóvel ou tire o cliente dele.",
            ),
            (
                &team.of_bia,
                "Este cliente está em um imóvel seu, que pode estar em Removidos. Um imóvel seu só aceita clientes que você trouxe. Mude antes o lado do imóvel ou tire o cliente dele.",
            ),
        ] {
            let asked = ask(who).await;
            refused(&asked, 409, "refused");
            assert_eq!(asked.1["error"]["message"], message);
        }
    }
    let of_agency = "UPDATE properties.properties SET belongs_to = 'agency' WHERE id = $1";
    let of_agency = sqlx::query(of_agency).bind(own).execute(&pool).await;
    of_agency.unwrap();
    let asked = ask(&team.of_ana).await;
    assert_eq!(asked.0, 201, "{}", asked.1);
}

/// Both wait for the customer, in each order, and only the first is done.
#[sqlx::test(migrations = false)]
async fn a_customer_does_not_change_origin_while_entering_an_own_property(pool: PgPool) {
    let team = Team::new(&pool).await;
    for enters_first in [true, false] {
        let rui = team.customer(&team.of_bia, "Rui da Bia").await;
        let own = team.property("captor", team.bia_id, &[]).await;
        let ask = format!("/api/contacts/{rui}/ownership-requests");
        let asked = team.call(&team.of_ana, "POST", &ask, json!({})).await;
        assert_eq!(asked.0, 201, "{}", asked.1);
        let request = asked.1["data"]["id"].as_str().unwrap();
        let version: i64 =
            sqlx::query_scalar("SELECT version FROM customers.contacts WHERE id = $1")
                .bind(rui)
                .fetch_one(&pool)
                .await
                .unwrap();
        let mut requests = [
            (
                "PUT",
                format!("/api/properties/{own}/owners"),
                json!({ "version": 1, "contact_ids": [rui] }),
            ),
            (
                "POST",
                format!("/api/ownership-requests/{request}/accept"),
                json!({ "version": version }),
            ),
        ];
        if !enters_first {
            requests.reverse();
        }
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(rui)
            .execute(&mut *held)
            .await
            .unwrap();
        let mut sent = Vec::new();
        for (method, uri, body) in requests {
            sent.push(spawn(&team.router, &team.of_bia, method, uri, body));
            wait_for_locks(&pool, sent.len() as i64).await;
        }
        held.commit().await.unwrap();
        let mut answers = Vec::new();
        for one in sent {
            answers.push(one.await.unwrap());
        }
        assert!((200..300).contains(&answers[0].0), "{}", answers[0].1);
        match enters_first {
            true => refused(&answers[1], 409, "refused"),
            false => refused(&answers[1], 422, "contact_ids"),
        }
    }
}

/// Two customers of different origins are refused before, so here the captor is the one that does not match.
#[sqlx::test(migrations = false)]
async fn a_merge_never_leaves_a_customer_in_the_own_property_of_another_broker(pool: PgPool) {
    let team = Team::new(&pool).await;
    for is_named_by_the_kept in [true, false] {
        let kept = team.customer(&team.of_bia, "Rui da Bia").await;
        let gone = team.customer(&team.of_bia, "Rui de novo").await;
        let named = if is_named_by_the_kept { kept } else { gone };
        let own = team.property("captor", team.caio_id, &[named]).await;
        let merge = async || {
            let body = json!({ "version": 1, "other_id": gone, "other_version": 1 });
            let uri = format!("/api/contacts/{kept}/merge");
            team.call(&team.of_bia, "POST", &uri, body).await
        };
        let state = async || -> (Vec<Uuid>, i64, i64) {
            let state = "SELECT array(SELECT contact_id FROM properties.owners WHERE property_id = $1), \
                         (SELECT count(*) FROM customers.contacts WHERE deleted_at IS NOT NULL), \
                         (SELECT count(*) FROM kernel.outbox)";
            let state = sqlx::query_as(state).bind(own);
            state.fetch_one(&pool).await.unwrap()
        };
        let before = state().await;
        let removed = "UPDATE properties.properties SET deleted_at = now(), \
                       removed_by_member_id = captor_member_id WHERE id = $1";
        for is_removed in [false, true] {
            if is_removed {
                let removed = sqlx::query(removed).bind(own).execute(&pool).await;
                removed.unwrap();
            }
            let answer = merge().await;
            refused(&answer, 409, "refused");
            let message =
                "Esta mudança não pode ser feita agora. Fale com o titular ou um administrador.";
            assert_eq!(answer.1["error"]["message"], message);
            assert_eq!(state().await, before);
        }
        let of_bia = "UPDATE properties.properties SET captor_member_id = $2, deleted_at = NULL, \
                      removed_by_member_id = NULL WHERE id = $1";
        let of_bia = sqlx::query(of_bia).bind(own).bind(team.bia_id);
        of_bia.execute(&pool).await.unwrap();
        let merged = merge().await;
        assert_eq!(merged.0, 200, "{}", merged.1);
        assert_eq!(state().await.0, [kept]);
    }
}

fn signed(signers: &[&str], starts_on: &str) -> Value {
    json!({ "purpose": "sale", "signer_ids": signers, "given_to": "Corretora Inventada",
        "is_exclusive": false, "starts_on": starts_on, "has_no_end": true })
}

#[sqlx::test(migrations = false)]
async fn a_correction_keeps_the_signer_and_the_tenant_the_captor_does_not_see(pool: PgPool) {
    let team = Team::new(&pool).await;
    let caio = &team.of_caio;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let otto = team.customer(&team.of_bia, "Otto da Bia").await;
    let lia = team.customer(caio, "Lia do Caio").await;
    let by_lia = lia.to_string();
    let property = team.property("agency", team.caio_id, &[rui, lia]).await;
    let of_property = format!("/api/properties/{property}");

    let (by_rui, by_otto) = (rui.to_string(), otto.to_string());
    let signers = [by_rui.as_str(), &by_lia];
    let id = property.to_string();
    let given = try_to_give(&team.router, &team.of_ana, &id, &signers).await;
    assert_eq!(given.0, 201, "{}", given.1);
    let rented = team.rent(&team.of_ana, property, terms(&[&by_lia], &by_otto, 5));
    let rented = rented.await;
    assert_eq!(rented.0, 201, "{}", rented.1);
    let authorization = given.1["data"]["id"].as_str().unwrap();
    let authorization = format!("{of_property}/authorizations/{authorization}");
    let rental = rented.1["data"]["id"].as_str().unwrap();
    let rental = format!("{of_property}/rentals/{rental}");
    let reference_in = |answer: &Value, list: &str| {
        let people = answer["data"][0][list].as_array().unwrap();
        let mut unseen = people.iter().filter_map(|one| one["reference"].as_str());
        unseen.next().unwrap().to_owned()
    };
    let read_by_caio = read(&team.router, caio, &format!("{of_property}/authorizations")).await;
    let signer = reference_in(&read_by_caio, "signers");
    let read_by_caio = read(&team.router, caio, &format!("{of_property}/rentals")).await;
    let tenant = reference_in(&read_by_caio, "tenants");

    let correct = async |uri: &str, version: i64, terms: Value| {
        let body = json!({ "version": version, "terms": terms });
        team.call(caio, "PUT", uri, body).await
    };
    let without = correct(&authorization, 1, signed(&[&by_lia], "2026-01-02")).await;
    refused(&without, 422, "signer_ids");
    let nina = team.customer(caio, "Nina do Caio").await.to_string();
    let without = correct(&rental, 1, terms(&[&by_lia], &nina, 6)).await;
    refused(&without, 422, "tenant_ids");
    let with = correct(&authorization, 1, signed(&[&signer, &by_lia], "2026-01-02")).await;
    assert_eq!(with.0, 200, "{}", with.1);
    let with = correct(&rental, 1, terms(&[&by_lia], &tenant, 6)).await;
    assert_eq!(with.0, 200, "{}", with.1);
    let ending = format!("{rental}/ending");
    let body = json!({ "version": 2, "ended_on": "2026-06-01" });
    let ended = team.call(caio, "POST", &ending, body).await;
    assert_eq!(ended.0, 200, "{}", ended.1);
    let undo = format!("{ending}?version=3");
    let undone = team.call(caio, "DELETE", &undo, Value::Null).await;
    assert_eq!(undone.0, 200, "{}", undone.1);

    // Who left with their broker is in no answer, and stays in the authorization.
    let left = "UPDATE customers.contacts SET transferred_at = now() WHERE id = $1";
    let left = sqlx::query(left).bind(rui).execute(&pool).await;
    left.unwrap();
    let only_the_day = correct(&authorization, 2, signed(&[&by_lia], "2026-01-03")).await;
    assert_eq!(only_the_day.0, 200, "{}", only_the_day.1);
    let mut kept: Vec<Uuid> =
        sqlx::query_scalar("SELECT contact_id FROM properties.authorization_signers")
            .fetch_all(&pool)
            .await
            .unwrap();
    kept.sort_unstable();
    let mut expected = [rui, lia];
    expected.sort_unstable();
    assert_eq!(kept, expected);
    let tenants = "SELECT contact_id FROM properties.rental_parties WHERE role = 'tenant'";
    let tenants: Vec<Uuid> = sqlx::query_scalar(tenants).fetch_all(&pool).await.unwrap();
    assert_eq!(tenants, [otto]);
}

/// The page of Caio was read before the owner of the account took Rui out of the property.
#[sqlx::test(migrations = false)]
async fn the_reference_of_who_is_no_longer_an_owner_finds_nobody(pool: PgPool) {
    let team = Team::new(&pool).await;
    let caio = &team.of_caio;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(caio, "Lia do Caio").await.to_string();
    let nina = team.customer(caio, "Nina do Caio").await.to_string();
    let property = team.property("agency", team.caio_id, &[rui]).await;
    let old = team.reference(property).await;
    let changed = team.set_owners(&team.of_ana, property, &[&lia]).await;
    assert_eq!(changed.0, 200, "{}", changed.1);

    let invented = Uuid::now_v7().to_string();
    let mut answers = Vec::new();
    for sent in [&invented, &old] {
        let signer = try_to_give(&team.router, caio, &property.to_string(), &[sent]).await;
        refused(&signer, 422, "signer_ids");
        let landlord = team.rent(caio, property, terms(&[sent], &nina, 5)).await;
        refused(&landlord, 422, "landlord_ids");
        answers.push([signer, landlord]);
    }
    assert_eq!(answers[0], answers[1]);
}

/// A new rental would keep them for longer than the deal does. The one they already were in goes on.
#[sqlx::test(migrations = false)]
async fn who_a_held_deal_keeps_enters_no_other_rental(pool: PgPool) {
    let team = Team::new(&pool).await;
    let ana = &team.of_ana;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(ana, "Lia da Ana").await;
    let (by_rui, by_lia) = (rui.to_string(), lia.to_string());
    let property = team.property("agency", team.caio_id, &[lia]).await;
    let other = team.property("agency", team.caio_id, &[lia, rui]).await;
    let fields = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let asked = ask_to_erase(&team.router, ana, rui, &fields).await;
    assert_eq!(asked.0, 201, "{}", asked.1);
    let rented = team
        .rent(ana, property, terms(&[&by_lia], &by_rui, 5))
        .await;
    assert_eq!(rented.0, 201, "{}", rented.1);
    team.retain(rui).await;

    let nina = team.customer(ana, "Nina da Ana").await.to_string();
    let mut guaranteed = terms(&[&by_lia], &nina, 5);
    guaranteed["guarantee"] = json!("guarantor");
    guaranteed["guarantor_ids"] = json!([by_rui]);
    let of_bia = team.property("captor", team.bia_id, &[rui]).await;
    let leo = team.customer(&team.of_bia, "Leo da Bia").await.to_string();
    // The request does not hold Ana, who did not bring them, and holds Bia, who reads of the deal first.
    for (who, there, terms, field) in [
        (ana, other, terms(&[&by_lia], &by_rui, 5), "tenant_ids"),
        (ana, other, terms(&[&by_rui], &nina, 5), "landlord_ids"),
        (ana, other, guaranteed, "guarantor_ids"),
        (
            &team.of_bia,
            of_bia,
            terms(&[&by_rui], &leo, 5),
            "landlord_ids",
        ),
    ] {
        let answer = team.rent(who, there, terms).await;
        refused(&answer, 422, field);
        assert_eq!(
            answer.1["error"]["message"],
            "Este cliente está em um negócio retido e não pode entrar em uma locação agora."
        );
    }
    assert_eq!(team.version(other).await, 1);
    assert_eq!(team.version(of_bia).await, 1);

    let rental = rented.1["data"]["id"].as_str().unwrap();
    let rental = format!("/api/properties/{property}/rentals/{rental}");
    let correction = json!({ "version": 1, "terms": terms(&[&by_lia], &by_rui, 6) });
    let adjustment = json!({ "version": 2, "starts_on": "2026-06-01", "from_rent_cents": 250_000,
        "agreed_rent_cents": 260_000 });
    let ending = json!({ "version": 3, "ended_on": "2026-07-01" });
    for (method, uri, body) in [
        ("PUT", rental.clone(), correction),
        ("POST", format!("{rental}/adjustments"), adjustment),
        ("POST", format!("{rental}/ending"), ending),
        ("DELETE", format!("{rental}/ending?version=4"), Value::Null),
    ] {
        let changed = team.call(ana, method, &uri, body).await;
        assert!((200..300).contains(&changed.0), "{uri} {}", changed.1);
    }
}

/// The request to erase, the departure, the hold and the removal answer the same to who sent the reference of
/// an owner they do not see.
#[sqlx::test(migrations = false)]
async fn a_refused_reference_never_says_why(pool: PgPool) {
    let team = Team::new(&pool).await;
    let caio = &team.of_caio;
    let nina = team.customer(caio, "Nina do Caio").await.to_string();
    let mut answers = Vec::new();
    for reason in ["erasure", "hold", "departure", "removal"] {
        let rui = team.customer(&team.of_bia, "Rui da Bia").await;
        let property = team.property("agency", team.caio_id, &[rui]).await;
        let sent = team.reference(property).await;
        match reason {
            "erasure" => {
                let fields = [
                    ("reason", b"A pessoa pediu".as_slice()),
                    ("current_password", PASSWORD.as_bytes()),
                ];
                let asked = ask_to_erase(&team.router, &team.of_ana, rui, &fields).await;
                assert_eq!(asked.0, 201, "{}", asked.1);
            }
            "hold" => team.retain(rui).await,
            _ => {
                let gone = match reason {
                    "departure" => {
                        "UPDATE customers.contacts SET transferred_at = now() WHERE id = $1"
                    }
                    _ => "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
                };
                let gone = sqlx::query(gone).bind(rui).execute(&pool).await;
                gone.unwrap();
            }
        }
        answers.push(team.rent(caio, property, terms(&[&sent], &nina, 5)).await);
        assert_eq!(team.version(property).await, 1, "{reason}");
    }
    refused(&answers[0], 409, "refused");
    for answer in &answers {
        assert_eq!(answer, &answers[0]);
    }
    assert_eq!(team.landlords().await, Vec::<Uuid>::new());
}

#[sqlx::test(migrations = false)]
async fn a_rental_is_refused_in_the_list_of_who_asked_to_be_erased(pool: PgPool) {
    let team = Team::new(&pool).await;
    let caio = &team.of_caio;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(caio, "Lia do Caio").await;
    let nina = team.customer(caio, "Nina do Caio").await;
    let (by_lia, by_nina) = (lia.to_string(), nina.to_string());
    let property = team.property("agency", team.caio_id, &[rui, lia]).await;
    let hers = team.property("agency", team.caio_id, &[nina]).await;
    let unseen = team.reference(property).await;
    let otto = team.customer(caio, "Otto do Caio").await.to_string();
    let rented = team.rent(caio, property, terms(&[&by_lia], &otto, 5)).await;
    assert_eq!(rented.0, 201, "{}", rented.1);

    let fields = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    for contact in [rui, nina] {
        let asked = ask_to_erase(&team.router, &team.of_ana, contact, &fields).await;
        assert_eq!(asked.0, 201, "{}", asked.1);
    }
    let mut guaranteed = terms(&[&by_lia], &otto, 5);
    guaranteed["guarantee"] = json!("guarantor");
    guaranteed["guarantor_ids"] = json!([by_nina]);
    let rental = rented.1["data"]["id"].as_str().unwrap();
    let rental = format!("/api/properties/{property}/rentals/{rental}");
    let body = json!({ "version": 1, "terms": guaranteed });
    let corrected = team.call(caio, "PUT", &rental, body).await;
    let mut two = terms(&[&by_lia], &otto, 5);
    two["tenant_ids"] = json!([otto, by_nina]);
    let body = json!({ "version": 1, "terms": two });
    let added = team.call(caio, "PUT", &rental, body).await;
    let as_landlord = team.rent(caio, hers, terms(&[&by_nina], &otto, 5)).await;
    let message = "Há um pedido aberto para apagar os dados deste cliente. Só o titular ou um administrador que não trouxe o cliente pode colocar esta pessoa na locação.";
    for (answer, field) in [
        (&corrected, "guarantor_ids"),
        (&added, "tenant_ids"),
        (&as_landlord, "landlord_ids"),
    ] {
        refused(answer, 422, field);
        assert_eq!(answer.1["error"]["message"], message);
    }
    // Of who Caio does not see, only that it cannot be now.
    let body = json!({ "version": 1, "terms": terms(&[&by_lia, &unseen], &otto, 5) });
    let hidden = team.call(caio, "PUT", &rental, body).await;
    refused(&hidden, 409, "refused");
    let hidden = hidden.1["error"]["message"].as_str().unwrap().to_owned();
    assert!(!hidden.contains("pedido"), "{hidden}");
    let by_the_owner = team.rent(&team.of_ana, hers, terms(&[&by_nina], &otto, 5));
    let by_the_owner = by_the_owner.await;
    assert_eq!(by_the_owner.0, 201, "{}", by_the_owner.1);
}

/// Whoever they are, the code of the form of another person answers as one that does not exist.
#[sqlx::test(migrations = false)]
async fn repeating_the_action_of_a_colleague_is_404_and_creates_nothing(pool: PgPool) {
    let team = Team::new(&pool).await;
    let mut new = super::properties::body();
    new["belongs_to"] = json!("captor");
    let send = async |session: &str| {
        let sent = team.call(session, "POST", "/api/properties", new.clone());
        sent.await
    };
    let first = send(&team.of_bia).await;
    assert_eq!(first.0, 201, "{}", first.1);
    let id = &first.1["data"]["id"];
    for colleague in [&team.of_caio, &team.of_ana] {
        let answer = send(colleague).await;
        refused(&answer, 404, "not_found");
        assert!(!answer.1.to_string().contains(id.as_str().unwrap()));
    }
    let again = send(&team.of_bia).await;
    assert_eq!((again.0, &again.1["data"]["id"]), (201, id));
    let all = "SELECT count(*) FROM properties.properties";
    let all: i64 = sqlx::query_scalar(all).fetch_one(&pool).await.unwrap();
    assert_eq!(all, 1);
}

#[sqlx::test(migrations = false)]
async fn the_name_of_an_owner_finds_only_what_already_says_who_the_owner_is(pool: PgPool) {
    let team = Team::new(&pool).await;
    let hidden = team.customer(&team.of_bia, "Lia Reservada").await;
    let seen = team.customer(&team.of_caio, "Eva Inventada").await;
    let of_caio = team.property("agency", team.caio_id, &[hidden, seen]).await;
    // Caio reads only their overview, and the second does not exist for him.
    let overview = team.property("agency", team.bia_id, &[hidden, seen]).await;
    team.property("captor", team.bia_id, &[hidden]).await;
    let search = async |session: &str, text: &str| {
        let body = json!({ "text": text });
        let uri = "/api/properties/searches";
        let (status, answer) = team.call(session, "POST", uri, body).await;
        assert_eq!(status, 200, "{answer}");
        answer
    };

    let nobody = search(&team.of_caio, "Nome Inexistente").await;
    assert_eq!(nobody["meta"]["total"], 0);
    assert_eq!(search(&team.of_caio, "Lia Reservada").await, nobody);
    let found = search(&team.of_caio, "eva").await;
    assert_eq!(found["meta"]["total"], 1, "not the overview {overview}");
    assert_eq!(found["data"][0]["id"], json!(of_caio));

    // Neither one of a customer of a colleague, in what she captures.
    assert_eq!(search(&team.of_bia, "eva").await, nobody);
    assert_eq!(search(&team.of_bia, "lia").await["meta"]["total"], 2);
    assert_eq!(search(&team.of_ana, "lia").await["meta"]["total"], 3);
}
