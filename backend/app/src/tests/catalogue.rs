use ::catalogue::{CatalogueContext, CataloguePorts, CatalogueSwitches, InMemoryCatalogue};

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
