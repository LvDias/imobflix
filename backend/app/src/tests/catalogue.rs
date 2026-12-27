mod accounts;
mod at_once;
mod changes;
mod isolation;
mod journey;
mod marked;
mod own_copy;
mod scene;
mod start;

use std::path::Path;

use ::catalogue::{
    Broker, CatalogueContext, CataloguePorts, CatalogueSwitches, Creci, InMemoryCatalogue,
};

use super::grants::sources;
use super::*;

/// On, with nobody in the list.
pub(super) fn context(pool: &PgPool) -> CatalogueContext {
    let ports = Arc::<InMemoryCatalogue>::default();
    CatalogueContext {
        pool: pool.clone(),
        switches: CatalogueSwitches {
            is_enabled: true,
            ..CatalogueSwitches::default()
        },
        ports: CataloguePorts {
            brokers: ports.clone(),
            offers: ports.clone(),
            addresses: ports.clone(),
            desk: ports.clone(),
            accesses: ports.clone(),
            limits: ports,
        },
    }
}

fn router_of(
    pool: &PgPool,
    catalogue: Option<CatalogueContext>,
    properties_enabled: bool,
) -> Router {
    let config = AuthConfig {
        properties_enabled,
        ..auth_config()
    };
    let auth = AuthContext::new(
        pool.clone(),
        config,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
        Arc::new(InMemoryStorage::default()),
    );
    let customers = customers_context(pool, &auth);
    showing_the_active_account(http::router(
        pool.clone(),
        auth,
        customers,
        http::Configured {
            catalogue,
            ..http::Configured::default()
        },
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ))
}

/// Without a session, a route that exists answers 401, and one that does not, 404.
#[tokio::test]
async fn off_or_without_the_properties_no_route_of_the_catalogue_exists() {
    let pool = unreachable_pool();
    let off = CatalogueContext {
        switches: CatalogueSwitches::default(),
        ..context(&pool)
    };
    let contract = serde_json::to_value(::catalogue::ApiDoc::openapi()).unwrap();
    for (router, expected) in [
        (router_of(&pool, None, true), 404),
        (router_of(&pool, Some(off), true), 404),
        (router_of(&pool, Some(context(&pool)), false), 404),
        (router_of(&pool, Some(context(&pool)), true), 401),
    ] {
        let mut asked = 0;
        for (path, operations) in contract["paths"].as_object().unwrap() {
            let uri = assistant_locks::with_ids(&format!("/api{path}"));
            for method in operations.as_object().unwrap().keys() {
                let method = method.to_uppercase();
                let answer = call(&router, "", &method, &uri, json!({})).await;
                assert_eq!(answer.0, expected, "{method} {path} {}", answer.1);
                asked += 1;
            }
        }
        assert_eq!(asked, 22);
    }
}

/// Nobody takes part in this version, whatever the account.
#[sqlx::test(migrations = false)]
async fn every_route_of_the_catalogue_is_not_found_for_a_signed_in_account(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let (_, me) = get_as(&router, &session, "/api/me").await;
    assert!(me["data"].get("catalogue_enabled").is_none(), "{me}");
    let contract = serde_json::to_value(::catalogue::ApiDoc::openapi()).unwrap();
    for (path, operations) in contract["paths"].as_object().unwrap() {
        let uri = assistant_locks::with_ids(&format!("/api{path}"));
        for method in operations.as_object().unwrap().keys() {
            let method = method.to_uppercase();
            let (status, answer) = call(&router, &session, &method, &uri, json!({})).await;
            let answer = (status, &answer["error"]["code"]);
            assert_eq!(answer, (404, &json!("not_found")), "{method} {path}");
        }
    }
}

/// Criteria 31 and 33: near a number, one line with the account, the name of the number and the total. What was looked
/// for is in none.
#[sqlx::test(migrations = false)]
async fn the_log_has_who_is_near_a_number_and_nothing_that_was_looked_for(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let creci = Creci::new("GO", "10001").unwrap();
    let catalogue = Arc::<InMemoryCatalogue>::default();
    catalogue.brokers.lock().unwrap().push(Broker {
        workspace_id: ana.workspace_id,
        professional_name: "Pessoa Marcada".into(),
        creci: creci.clone(),
        is_company: false,
        cities: Vec::new(),
    });
    sqlx::query(
        "INSERT INTO catalogue.participants VALUES ($1, '+5562900000001', 1, now(), $1, 1)",
    )
    .bind(ana.workspace_id)
    .execute(&pool)
    .await
    .unwrap();
    let mut context = context(&pool);
    context.switches.accounts.insert(ana.workspace_id, creci);
    context.switches.limits.pages_per_day = 5;
    context.ports.brokers = catalogue;
    let router = router_of(&pool, Some(context), true);
    let session = ana.sign_in(&router).await;
    let asked = async {
        let list = "/api/catalogue/offers?state=GO&city=Cidade-Marcada&district=Setor-Marcado";
        for expected in [200, 200, 200, 200, 200, 429] {
            let (status, answer) = call(&router, &session, "GET", list, json!({})).await;
            assert_eq!(status, expected, "{answer}");
        }
        let creci = json!({ "state": "GO", "number": "Marcado77" });
        let search = "/api/catalogue/brokers/search";
        let answer = call(&router, &session, "POST", search, creci).await;
        assert_eq!(answer.0, 404);
    };
    let ((), logs) = plain_logs::logs_of(asked).await;
    let near: Vec<&str> = logs
        .lines()
        .filter(|line| line.contains("near a number"))
        .collect();
    assert_eq!(near.len(), 1, "{logs}");
    let account = ana.workspace_id.to_string();
    for part in [account.as_str(), "pages_per_day", "total=4"] {
        assert!(near[0].contains(part), "{}", near[0]);
    }
    assert!(!logs.contains("Marcad"), "{logs}");
}

/// The names of the functions of `text` that take one of these types.
fn taking<'a>(text: &'a str, types: &[&str]) -> Vec<&'a str> {
    let functions = text.split("fn ").skip(1);
    let taking = functions.filter_map(|function| {
        let (name, rest) = function.split_once(['(', '<'])?;
        let ends = [" {\n", ";\n", "\n{"];
        let end = ends.iter().filter_map(|end| rest.find(end)).min();
        let signature = &rest[..end.unwrap_or(rest.len())];
        let parameters = signature
            .rsplit_once(" -> ")
            .map_or(signature, |(before, _)| before);
        let takes = types.iter().any(|name| parameters.contains(name));
        takes.then_some(name)
    });
    taking.collect()
}

#[test]
fn a_function_that_takes_the_reader_is_found() {
    let text = "fn a(\n    &self,\n    reader: &CatalogueReader,\n) -> X {\n}\nfn b(id: Uuid) -> CatalogueReader {\n}\n\
                fn c(id: Uuid);\nfn d<T>(one: CatalogueReader, two: T)\nwhere\n    T: X,\n{\n}\n";
    assert_eq!(taking(text, &["CatalogueReader"]), ["a", "d"]);
}

/// Criterion 44: every function that may read or write something of another account by the reader that it takes, or by who
/// went through the door with it. A new line is read by security-qa.
#[test]
fn only_these_functions_take_the_reader() {
    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for folder in ["app/src", "crates"] {
        sources(&backend.join(folder), &mut files);
    }
    let mut found = Vec::new();
    for path in &files {
        let text = std::fs::read_to_string(path).unwrap();
        let functions = taking(&text, &["CatalogueReader", "CatalogueViewer", "Entered"]);
        if !functions.is_empty() {
            let file = path.strip_prefix(backend).unwrap().to_str().unwrap();
            found.push(format!("{file}: {}", functions.join(" ")));
        }
    }
    found.sort();
    assert_eq!(
        found,
        [
            "app/src/catalogue_ports.rs: viewer places page offer photo captor_of captors_of read open",
            "crates/catalogue/src/application/fakes.rs: seen places page offer photo captor_of captors_of read open",
            "crates/catalogue/src/application/ports.rs: places page offer photo captor_of captors_of read open",
            "crates/catalogue/src/application/usecases/desk/mod.rs: readers refuse_own with_creci",
            "crates/catalogue/src/application/usecases/request/mod.rs: captors sent_one sent",
            "crates/catalogue/src/application/usecases/request/reading.rs: latest",
            "crates/properties/src/application/repositories/traits/catalogue_reader_repository.rs: places page offer stored_photo captor_of captors_of address",
            "crates/properties/src/application/usecases/catalogue_reader/mod.rs: photo",
            "crates/properties/src/infra/database/postgres_catalogue_desk_repository.rs: open_access",
            "crates/properties/src/infra/database/postgres_catalogue_reader_repository.rs: places page offer stored_photo captor_of captors_of address",
        ]
    );
}

/// Criterion 44: where something of another account may be read or written. A new line is read by security-qa.
#[test]
fn only_these_files_reach_another_account() {
    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for folder in ["app/src", "crates"] {
        sources(&backend.join(folder), &mut files);
    }
    let naming = |names: &[&str]| -> Vec<String> {
        let mut found = Vec::new();
        for path in &files {
            let text = std::fs::read_to_string(path).unwrap();
            if names.iter().any(|name| text.contains(name)) {
                let file = path.strip_prefix(backend).unwrap();
                found.push(file.to_str().unwrap().to_owned());
            }
        }
        found.sort();
        found
    };
    let tables = [
        "catalogue.participants",
        "catalogue.address_",
        "catalogue.readings",
        "catalogue.showings",
        "catalogue.daily_totals",
        "catalogue.blocks",
        "properties.catalogue_",
    ];
    let closed: [(&[&str], &[&str]); 8] = [
        (
            &tables,
            &[
                "crates/catalogue/src/infra/database/own_data.rs",
                "crates/catalogue/src/infra/database/postgres_block_repository.rs",
                "crates/catalogue/src/infra/database/postgres_counting_repository.rs",
                "crates/catalogue/src/infra/database/postgres_participant_repository.rs",
                "crates/catalogue/src/infra/database/postgres_request_repository.rs",
                "crates/properties/src/infra/database/catalogue_epoch.rs",
                "crates/properties/src/infra/database/catalogue_gate.rs",
                "crates/properties/src/infra/database/postgres_catalogue_desk_repository.rs",
                "crates/properties/src/infra/database/postgres_catalogue_reader_repository.rs",
                // Only whether the own property is offered, to count its new photos.
                "crates/properties/src/infra/database/postgres_site_listing_repository.rs",
                "crates/properties/src/infra/database/site_listing_copy.rs",
            ],
        ),
        (
            &["CatalogueReader"],
            &[
                "app/src/catalogue_ports.rs",
                "crates/catalogue/src/application/door.rs",
                "crates/catalogue/src/application/fakes.rs",
                "crates/catalogue/src/application/ports.rs",
                "crates/catalogue/src/lib.rs",
                "crates/properties/src/application/scope.rs",
            ],
        ),
        (
            &["CatalogueReader::new("],
            &["crates/catalogue/src/application/door.rs"],
        ),
        (
            &["CatalogueViewer"],
            &[
                "app/src/catalogue_ports.rs",
                "crates/properties/src/application/repositories/traits/catalogue_reader_repository.rs",
                "crates/properties/src/application/scope.rs",
                "crates/properties/src/application/usecases/catalogue_reader/mod.rs",
                "crates/properties/src/infra/database/postgres_catalogue_desk_repository.rs",
                "crates/properties/src/infra/database/postgres_catalogue_reader_repository.rs",
                "crates/properties/src/lib.rs",
            ],
        ),
        (
            &["PostgresCatalogueBrokerRepository"],
            &[
                "crates/auth/src/context.rs",
                "crates/auth/src/infra/database/mod.rs",
                "crates/auth/src/infra/database/postgres_catalogue_broker_repository.rs",
            ],
        ),
        // Who the gate let through is only known by who calls it.
        (
            &["catalogue_gate::"],
            &[
                "crates/properties/src/infra/database/postgres_catalogue_desk_repository.rs",
                "crates/properties/src/infra/database/postgres_catalogue_reader_repository.rs",
            ],
        ),
        // With the place of the file.
        (
            &["stored_photo("],
            &[
                "crates/properties/src/application/repositories/traits/catalogue_reader_repository.rs",
                "crates/properties/src/application/usecases/catalogue_reader/mod.rs",
                "crates/properties/src/infra/database/postgres_catalogue_reader_repository.rs",
            ],
        ),
        // The adapter in `app`, and no other.
        (
            &["CatalogueViewer::admitted("],
            &["app/src/catalogue_ports.rs"],
        ),
    ];
    for (names, expected) in closed {
        assert_eq!(naming(names), expected, "{names:?}");
    }
}
