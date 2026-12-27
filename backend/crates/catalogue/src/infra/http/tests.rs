mod accounts;

use std::sync::Arc;

use axum::Extension;
use axum::body::Body;
use axum::http::Request;
use shared_kernel::{Actor, Channel};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::fakes::InMemoryCatalogue;
use crate::application::switches::CatalogueSwitches;
use crate::context::CataloguePorts;

fn context() -> CatalogueContext {
    let catalogue = Arc::<InMemoryCatalogue>::default();
    CatalogueContext {
        pool: PgPoolOptions::new()
            .connect_lazy("postgres://nobody@localhost:1/nothing")
            .unwrap(),
        switches: CatalogueSwitches::default(),
        ports: CataloguePorts {
            brokers: catalogue.clone(),
            offers: catalogue.clone(),
            addresses: catalogue.clone(),
            desk: catalogue.clone(),
            accesses: catalogue.clone(),
            limits: catalogue,
        },
    }
}

/// Each route that waits for its handler is there: without the account 401, for another channel a change is 403, and the rest is
/// the 404 of who does not take part.
#[tokio::test]
async fn every_route_of_the_contract_answers_as_to_who_does_not_take_part() {
    let router = router(&context());
    let actor = |channel| Actor::new(Uuid::now_v7(), Uuid::now_v7(), Vec::new(), channel);
    let mut asked = 0;
    let contract = serde_json::to_value(ApiDoc::openapi()).unwrap();
    for (path, operations) in contract["paths"].as_object().unwrap() {
        // Written: each has its own tests, with the accounts of section 9.
        if path.contains("/requests") || path.ends_with("/notices") {
            continue;
        }
        let parts = path.split('/').map(|part| match part {
            "{width}" => "320".into(),
            part if part.starts_with('{') => Uuid::now_v7().to_string(),
            part => part.to_string(),
        });
        let uri = parts.collect::<Vec<_>>().join("/");
        for method in operations.as_object().unwrap().keys() {
            let method = method.to_uppercase();
            let ask = async |router: Router| {
                let request = Request::builder().method(method.as_str()).uri(&uri);
                let request = request.body(Body::empty()).unwrap();
                router.oneshot(request).await.unwrap().status().as_u16()
            };
            let web = router.clone().layer(Extension(actor(Channel::Web)));
            let chat = router.clone().layer(Extension(actor(Channel::Assistant)));
            let of_chat = if method == "GET" { 404 } else { 403 };
            let answers = [ask(router.clone()).await, ask(web).await, ask(chat).await];
            assert_eq!(answers, [401, 404, of_chat], "{method} {path}");
            asked += 1;
        }
    }
    assert_eq!(asked, 13);
}
