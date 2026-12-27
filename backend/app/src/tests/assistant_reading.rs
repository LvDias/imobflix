use std::collections::BTreeSet;

use assistant_tools::{call as call_tool, catalog};
use axum::Extension;

use super::assistant_locks::{
    ONLY_THE_ROUTE_LOCK, contexts, session_of, stored, turn_personal_books, with_ids,
};
use super::*;
use crate::channel_routes;

const CPF: &str = "529.982.247-25";
const NOT_IN_THE_CHAT: &str = "Isto não aparece no chat. Veja na tela.";

pub(super) fn api(pool: &PgPool) -> Router {
    let (auth, customers) = contexts(pool);
    Router::new().nest(
        "/api",
        http::closed_api(
            pool.clone(),
            &auth,
            customers,
            sites::configured(pool, []),
            roomy(),
            UploadLimits::default(),
        ),
    )
}

async fn chat_of(pool: &PgPool, person: &Person) -> Actor {
    let (auth, _) = contexts(pool);
    let user = session_of(pool, person.user_id).await;
    let actor = auth.assistant_actor(&user, person.workspace_id).await;
    actor.unwrap()
}

async fn ask(api: &Router, actor: &Actor, name: &str, input: Value) -> Result<Value, UseCaseError> {
    let catalog = catalog();
    let tool = catalog.iter().find(|tool| tool.name == name).unwrap();
    call_tool(api, actor.clone(), tool, &input).await
}

#[test]
fn the_open_routes_are_those_of_the_catalog() {
    let of_the_catalog: BTreeSet<_> = catalog()
        .iter()
        .map(|tool| (tool.method, tool.path))
        .collect();
    let open: BTreeSet<_> = channel_routes::OPEN.iter().copied().collect();
    assert_eq!(open, of_the_catalog);
    assert!(catalog().iter().all(|tool| tool.reads_only));
}

fn full(doc: &Value, schema: &Value) -> Value {
    if let Some(name) = schema["$ref"].as_str() {
        return full(doc, doc.pointer(name.trim_start_matches('#')).unwrap());
    }
    for joined in ["allOf", "oneOf"] {
        let Some(parts) = schema[joined].as_array() else {
            continue;
        };
        let parts = parts.iter().filter(|part| part["type"] != "null");
        return parts
            .map(|part| full(doc, part))
            .reduce(|mut all, part| match (all.as_object_mut(), part) {
                (Some(fields), Value::Object(part)) => {
                    for (name, value) in part {
                        fields.entry(name).or_insert(value);
                    }
                    all
                }
                _ => all,
            })
            .unwrap();
    }
    if let Some(fields) = schema["properties"].as_object() {
        let fields = fields.iter();
        return fields
            .map(|(name, schema)| (name.clone(), full(doc, schema)))
            .collect();
    }
    if !schema["items"].is_null() {
        return json!([full(doc, &schema["items"])]);
    }
    let options = schema["enum"].as_array();
    options.map_or(json!("x"), |options| options[0].clone())
}

fn fields_of(value: &Value, path: &str, found: &mut BTreeSet<String>) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                fields_of(value, &format!("{path}.{name}"), found);
            }
        }
        Value::Array(values) if !values.is_empty() => {
            for value in values {
                fields_of(value, path, found);
            }
        }
        _ => {
            found.insert(path.trim_start_matches('.').to_string());
        }
    }
}

#[test]
fn only_the_fields_listed_here_go_out() {
    let doc = serde_json::to_value(http::ApiDoc::openapi()).unwrap();
    let mut listed = String::new();
    for tool in catalog() {
        let answer = &doc["paths"][tool.path]["get"]["responses"]["200"];
        let body = full(&doc, &answer["content"]["application/json"]["schema"]);
        let mut found = BTreeSet::new();
        fields_of(&tool.answer(&Value::Null, &body), "", &mut found);
        listed.push_str(&format!("{}\n", tool.name));
        for field in found {
            listed.push_str(&format!("  {field}\n"));
        }
    }
    assert_eq!(listed, include_str!("assistant_fields.txt"));
}

#[sqlx::test(migrations = false)]
async fn each_tool_reads_what_the_person_sees_and_writes_nothing(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    let post = async |uri: &str, body: Value| {
        let (status, answer) = call(&web, &session, "POST", uri, body).await;
        assert_eq!(status, 201, "{uri} {answer}");
        answer["data"]["id"].as_str().unwrap().to_string()
    };
    let contact = json!({ "name": "Cliente Inventado", "whatsapp": "62987654321",
        "document": { "type": "cpf", "value": CPF }, "notes": format!("Anotei o CPF {CPF}") });
    let contact = post("/api/contacts", contact).await;
    let deal = json!({ "contact_id": contact, "property_title": "Casa Inventada",
        "value_cents": 50_000_000 });
    let deal = post("/api/deals", deal).await;
    let fee = json!({ "version": 1, "fee": { "amount_cents": 777_123 }, "description": format!("CPF {CPF}") });
    let (status, answer) = call(&web, &session, "PATCH", &format!("/api/deals/{deal}"), fee).await;
    assert_eq!(status, 200, "{answer}");
    let member: Uuid = sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1")
        .bind(ana.user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let follow_up = json!({ "action": "Ligar", "due_on": "2027-01-10", "assignee_id": member, "contact_id": contact });
    post("/api/follow-ups", follow_up).await;
    let note = json!({ "contact_id": contact, "kind": "note", "occurred_at": "2026-12-20T12:00:00Z", "text": format!("Falou o CPF {CPF}") });
    post("/api/activities", note).await;

    let api = api(&pool);
    let chat = chat_of(&pool, &ana).await;
    let mut asked = BTreeSet::new();
    let mut answers = Vec::new();
    for (tool, input) in [
        ("search_contacts", json!({ "text": "inventado" })),
        ("read_contact", json!({ "id": contact })),
        ("read_contact_timeline", json!({ "id": contact })),
        (
            "list_follow_ups",
            json!({ "assignee": "me", "when": "next" }),
        ),
        ("list_stages", json!({})),
        (
            "list_deals",
            json!({ "customer": "inventado", "sort": "highest_value" }),
        ),
        ("read_deal", json!({ "id": deal })),
    ] {
        let before = stored(&pool).await;
        let answer = ask(&api, &chat, tool, input).await.unwrap();
        assert_eq!(before, stored(&pool).await, "{tool}");
        let text = answer.to_string();
        for hidden in [CPF, "52998224725", "777123"] {
            assert!(!text.contains(hidden), "{tool} {text}");
        }
        asked.insert(tool);
        answers.push(answer);
    }
    let of_finance = finance_inputs("").map(|(tool, _)| tool);
    let every_tool = catalog().iter().map(|tool| tool.name).collect();
    assert_eq!(
        asked.into_iter().chain(of_finance).collect::<BTreeSet<_>>(),
        every_tool
    );

    let [found, record, timeline, follow_ups, stages, deals, opened] =
        <[Value; 7]>::try_from(answers).unwrap();
    assert_eq!(found["contacts"][0]["id"], json!(contact));
    assert_eq!(
        found["contacts"][0]["link"],
        json!(format!("/clientes/{contact}"))
    );
    assert_eq!(found["has_more"], json!(false));
    let record = &record["contact"];
    assert_eq!(record["whatsapp"], found["contacts"][0]["whatsapp"]);
    assert_eq!(
        record["masked_document"],
        json!({ "type": "cpf", "ending": "25" })
    );
    assert_eq!(record["notes"], "Anotei o CPF [CPF oculto]");
    assert_eq!(record["files"]["notice"], NOT_IN_THE_CHAT);
    assert!(timeline.to_string().contains("Falou o CPF [CPF oculto]"));
    assert_eq!(follow_ups["follow_ups"][0]["action"], "Ligar");
    assert_eq!(follow_ups["without_assignee"]["notice"], NOT_IN_THE_CHAT);
    let first_stage = &stages["stages"][0]["id"];
    assert_eq!(&deals["deals"][0]["stage_id"], first_stage);
    assert_eq!(opened["deal"]["value_cents"], json!(50_000_000));
    assert_eq!(opened["deal"]["commission"]["notice"], NOT_IN_THE_CHAT);

    let stranger = json!({ "id": Uuid::now_v7() });
    let missing = ask(&api, &chat, "read_contact", stranger).await;
    assert!(matches!(missing, Err(UseCaseError::NotFound(_))));

    let as_the_chat = api.layer(Extension(chat));
    for typed in ["529.982.247-25", "52998224725", "529", "247-25"] {
        let uri = format!("/api/contacts?text={typed}");
        let (status, answer) = get_as(&as_the_chat, "", &uri).await;
        assert_eq!(
            (status, &answer["meta"]["total"]),
            (StatusCode::OK, &json!(0)),
            "{typed}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_tool_is_called_only_by_the_chat_and_the_routes_of_the_person_stay_closed(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    let chat = chat_of(&pool, &ana).await;
    let owner = Actor::new(
        ana.user_id,
        ana.workspace_id,
        vec!["customer:read".into(), "customer:read_all".into()],
        Channel::Web,
    );
    let api = api(&pool);
    let refused = ask(&api, &owner, "list_stages", json!({})).await;
    assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    assert!(ask(&api, &chat, "list_stages", json!({})).await.is_ok());

    let (auth, customers) = contexts(&pool);
    let routes = http::routes_without_the_lock(
        pool.clone(),
        &auth,
        customers,
        sites::configured(&pool, []),
        roomy(),
    );
    let without_the_route_lock = Router::new().nest("/api", routes);
    let reads = ["/api/me", "/api/sessions", "/api/two-factor"];
    for uri in reads {
        let (with_a_session, _) = get_as(&web, &session, uri).await;
        assert_eq!(with_a_session, StatusCode::OK, "{uri}");
    }
    let writes = ONLY_THE_ROUTE_LOCK.map(|route| route.split_once(' ').unwrap());
    for (method, path) in reads.map(|path| ("GET", path)).into_iter().chain(writes) {
        let mut tool = catalog()
            .into_iter()
            .find(|tool| tool.name == "list_stages")
            .unwrap();
        (tool.method, tool.path) = (method, with_ids(path).leak());
        let answer = call_tool(&without_the_route_lock, chat.clone(), &tool, &json!({})).await;
        assert!(
            matches!(answer, Err(UseCaseError::Unauthorized)),
            "{method} {path}"
        );
        let answer = call_tool(&api, chat.clone(), &tool, &json!({})).await;
        assert!(
            matches!(answer, Err(UseCaseError::Forbidden)),
            "{method} {path}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn in_an_agency_the_tools_show_a_broker_only_their_customers(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let (_, [_, bia, caio]) = customer_ownership::agency(&pool).await;
    let mut brought = Vec::new();
    let mut deals = Vec::new();
    for person in [&bia, &caio] {
        let session = person.sign_in(&web).await;
        let name = "Cliente Inventado";
        let contact = customer_ownership::register(&web, &session, name, Some("me")).await;
        let deal = json!({ "contact_id": contact, "property_title": "Casa Inventada" });
        let (status, deal) = call(&web, &session, "POST", "/api/deals", deal).await;
        assert_eq!(status, 201, "{deal}");
        let member = customer_ownership::member_of(&pool, person).await;
        let follow_up = json!({ "action": "Ligar", "due_on": "2027-01-10", "assignee_id": member, "contact_id": contact });
        let (status, made) = call(&web, &session, "POST", "/api/follow-ups", follow_up).await;
        assert_eq!(status, 201, "{made}");
        brought.push(contact);
        deals.push(deal["data"]["id"].clone());
    }
    let (api, chat) = (api(&pool), chat_of(&pool, &bia).await);
    let found = ask(
        &api,
        &chat,
        "search_contacts",
        json!({ "text": "inventado" }),
    )
    .await;
    let found = found.unwrap();
    assert_eq!(found["total"], json!(1));
    assert_eq!(found["contacts"][0]["id"], json!(brought[0]));
    let listed = ask(&api, &chat, "list_deals", json!({})).await.unwrap();
    assert_eq!(listed["total"], json!(1));
    assert_eq!(listed["deals"][0]["id"], deals[0]);
    let listed = ask(&api, &chat, "list_follow_ups", json!({}))
        .await
        .unwrap();
    // The screen has the number of the customer, and the chat never does.
    let session = bia.sign_in(&web).await;
    let (_, on_screen) = call(&web, &session, "GET", "/api/follow-ups", Value::Null).await;
    let number = on_screen["data"][0]["contact"]["whatsapp"].as_str();
    assert!(!listed.to_string().contains(number.unwrap()), "{listed}");
    let of = |follow_up: &Value| follow_up["contact"]["id"].clone();
    let listed: Vec<_> = listed["follow_ups"]
        .as_array()
        .unwrap()
        .iter()
        .map(of)
        .collect();
    assert_eq!(listed, [json!(brought[0])]);
    let own = ask(&api, &chat, "read_deal", json!({ "id": deals[0] })).await;
    assert!(own.is_ok());
    let hidden = ask(&api, &chat, "read_deal", json!({ "id": deals[1] })).await;
    assert!(matches!(hidden, Err(UseCaseError::NotFound(_))));
    for (contact, visible) in [(brought[0], true), (brought[1], false)] {
        for tool in ["read_contact", "read_contact_timeline"] {
            let answer = ask(&api, &chat, tool, json!({ "id": contact })).await;
            match visible {
                true => assert!(answer.is_ok(), "{tool}"),
                false => assert!(matches!(answer, Err(UseCaseError::NotFound(_))), "{tool}"),
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_personal_book_is_nowhere_in_the_chat_until_its_owner_turns_it_on_for_themselves(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    let post = async |uri: &str, body: Value| {
        let uri = format!("/api/finance{uri}");
        let (status, answer) = call(&web, &session, "POST", &uri, body).await;
        assert_eq!(status, 201, "{uri} {answer}");
        answer["data"].clone()
    };
    let today = clock::business_date(clock::now());
    let member: Uuid = sqlx::query_scalar("SELECT id FROM auth.members")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut books = Vec::new();
    for (name, kind) in [("Empresa", "business"), ("Particular", "personal")] {
        let book = json!({ "action_id": Uuid::now_v7(), "name": name, "kind": kind });
        let book = post("/books", book).await["id"]
            .as_str()
            .unwrap()
            .to_string();
        let uri = format!("/api/finance/books/{book}/catalog");
        let (_, catalog) = get_as(&web, &session, &uri).await;
        let category = |group: &str| {
            let mut categories = catalog["data"]["categories"].as_array().unwrap().iter();
            let found = categories.find(|category| category["group"] == group);
            found.map_or(Value::Null, |category| category["id"].clone())
        };
        let categories = ["expense", "withdrawal", "income"].map(category);
        let entry = json!({
            "action_id": Uuid::now_v7(), "date": "2026-01-10", "description": format!("Compra {name} {CPF}"),
            "category": categories[0], "payment_method": "pix", "amount": 10_000,
            "status": "settled", "frequency": "once",
        });
        post(&format!("/books/{book}/entries"), entry).await;
        let charge = json!({
            "action_id": Uuid::now_v7(), "name": format!("Conta {name}"), "payment_method": "boleto",
            "card": null, "amount": 15_000, "frequency": "monthly", "month": null, "due_day": today.day().min(28),
            "notice_day": 1, "category": categories[0], "subcategory": null, "responsible": member,
            "notify": true, "paid_until": (today - time::Duration::days(60)).to_string(),
        });
        post(&format!("/books/{book}/charges"), charge).await;
        books.push((book, categories));
    }
    let (company, of_company) = &books[0];
    let (personal, of_personal) = &books[1];
    let transfer = json!({
        "action_id": Uuid::now_v7(), "date": "2026-01-12", "amount": 5_000, "status": "settled",
        "description": "Retirada Particular", "note": "Bilhete Reservado", "sender": { "book": company, "category": of_company[1] },
        "receiver": { "book": personal, "category": of_personal[2] },
    });
    post("/transfers", transfer).await;

    let api = api(&pool);
    let chat = chat_of(&pool, &ana).await;
    for (tool, input) in finance_inputs(company) {
        let before = stored(&pool).await;
        let answer = ask(&api, &chat, tool, input).await.unwrap();
        assert_eq!(before, stored(&pool).await, "{tool}");
        let text = answer.to_string();
        for hidden in ["Particular", "Bilhete", personal, CPF] {
            assert!(!text.contains(hidden), "{tool} {text}");
        }
        match tool {
            "list_books" => assert_eq!(
                answer["books"],
                json!([{ "id": company, "name": "Empresa", "link": format!("/financeiro?livro={company}") }])
            ),
            "list_entries" => {
                assert_eq!(answer["total"], json!(2));
                assert_eq!(answer["totals"]["withdrawal"], json!(5_000));
                assert!(text.contains("Transferência com outro livro"));
                assert!(text.contains("Compra Empresa [CPF oculto]"));
            }
            "list_charge_notices" => {
                assert_eq!(answer["total"], json!(1));
                assert_eq!(answer["notices"][0]["name"], "Conta Empresa");
            }
            "read_budgets" => assert_eq!(answer["without_budget"][0]["counted"], json!(10_000)),
            "read_period_summary" => {
                assert_eq!(
                    answer["month"]["statement"]["expense"]["settled"],
                    json!(10_000)
                );
            }
            _ => assert_eq!(answer["months"].as_array().unwrap().len(), 12),
        }
    }
    for (tool, input) in finance_inputs(personal) {
        if input.get("book_id").is_some() {
            let answer = ask(&api, &chat, tool, input).await;
            assert!(matches!(answer, Err(UseCaseError::NotFound(_))), "{tool}");
        }
    }
    let searched = json!({ "book_id": company, "text": "Particular" });
    let searched = ask(&api, &chat, "list_entries", searched).await.unwrap();
    assert_eq!(searched["total"], json!(0));

    turn_personal_books(&pool, ana.user_id, true).await;
    for (tool, input) in finance_inputs(personal) {
        let before = stored(&pool).await;
        let answer = ask(&api, &chat, tool, input).await.unwrap();
        assert_eq!(before, stored(&pool).await, "{tool}");
        if ["list_books", "list_entries", "list_charge_notices"].contains(&tool) {
            assert!(answer.to_string().contains("Particular"), "{tool} {answer}");
        }
    }
    let listed = json!({ "book_id": company });
    let listed = ask(&api, &chat, "list_entries", listed).await.unwrap();
    let text = listed.to_string();
    assert!(text.contains("Transferência com outro livro"), "{text}");
    assert!(
        !text.contains("Particular") && !text.contains("Bilhete"),
        "{text}"
    );
    let searched = json!({ "book_id": company, "text": "Particular" });
    let searched = ask(&api, &chat, "list_entries", searched).await.unwrap();
    assert_eq!(searched["total"], json!(0));
    let of_the_admin = bia_as_admin_with(&pool, &ana, personal).await;
    let books = ask(&api, &of_the_admin, "list_books", json!({})).await;
    assert_eq!(books.unwrap()["books"], json!([]));
    turn_personal_books(&pool, ana.user_id, false).await;
    let books = ask(&api, &chat, "list_books", json!({})).await.unwrap();
    assert_eq!(books["books"].as_array().unwrap().len(), 1);
}

async fn bia_as_admin_with(pool: &PgPool, ana: &Person, book: &str) -> Actor {
    let bia = Person::bia(pool, "admin").await;
    let member: Uuid = sqlx::query_scalar(
        "UPDATE auth.members SET workspace_id = $1, finance_granted = true WHERE user_id = $2 RETURNING id",
    )
    .bind(ana.workspace_id)
    .bind(bia.user_id)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.book_access (workspace_id, book_id, member_id) VALUES ($1, $2, $3)",
    )
    .bind(ana.workspace_id)
    .bind(book.parse::<Uuid>().unwrap())
    .bind(member)
    .execute(pool)
    .await
    .unwrap();
    let bia = Person {
        workspace_id: ana.workspace_id,
        ..bia
    };
    bia.sign_in(&router(pool.clone())).await;
    turn_personal_books(pool, bia.user_id, true).await;
    chat_of(pool, &bia).await
}

fn finance_inputs(book: &str) -> [(&'static str, Value); 6] {
    let month = json!({ "book_id": book, "year": 2026, "month": 1 });
    [
        ("list_books", json!({})),
        ("read_period_summary", month.clone()),
        ("list_entries", month.clone()),
        ("list_charge_notices", json!({})),
        ("read_budgets", month),
        (
            "read_monthly_totals",
            json!({ "book_id": book, "year": 2026 }),
        ),
    ]
}

pub(super) struct Account {
    pub(super) person: Person,
    mark: &'static str,
    contact: String,
    deal: String,
    book: String,
}

pub(super) async fn account(
    pool: &PgPool,
    web: &Router,
    person: Person,
    mark: &'static str,
) -> Account {
    let session = person.sign_in(web).await;
    let post = async |uri: &str, body: Value| {
        let (status, answer) = call(web, &session, "POST", uri, body).await;
        assert_eq!(status, 201, "{uri} {answer}");
        answer["data"].clone()
    };
    let id = |made: Value| made["id"].as_str().unwrap().to_string();
    let member = customer_ownership::member_of(pool, &person).await;
    let named = |text: &str| format!("{text} {mark}");
    let contact = json!({ "name": named("Cliente"), "whatsapp": "62987654321" });
    let contact = id(post("/api/contacts", contact).await);
    let deal = json!({ "contact_id": contact, "property_title": named("Casa") });
    let deal = id(post("/api/deals", deal).await);
    let follow_up = json!({ "action": named("Ligar"), "due_on": "2027-01-10", "assignee_id": member, "contact_id": contact });
    post("/api/follow-ups", follow_up).await;
    let note = json!({ "contact_id": contact, "kind": "note", "occurred_at": "2026-12-20T12:00:00Z", "text": named("Nota") });
    post("/api/activities", note).await;
    let book = json!({ "action_id": Uuid::now_v7(), "name": named("Empresa"), "kind": "business" });
    let book = id(post("/api/finance/books", book).await);
    let uri = format!("/api/finance/books/{book}");
    let category = json!({ "name": named("Gasto"), "group": "expense" });
    let category = post(&format!("{uri}/categories"), category).await["id"].clone();
    let entry = json!({
        "action_id": Uuid::now_v7(), "date": "2026-01-10", "description": named("Compra"),
        "category": category, "payment_method": "pix", "amount": 10_000,
        "status": "settled", "frequency": "once",
    });
    post(&format!("{uri}/entries"), entry).await;
    let today = clock::business_date(clock::now());
    let charge = json!({
        "action_id": Uuid::now_v7(), "name": named("Conta"), "payment_method": "boleto",
        "card": null, "amount": 15_000, "frequency": "monthly", "month": null, "due_day": 5,
        "notice_day": 1, "category": category, "subcategory": null, "responsible": member,
        "notify": true, "paid_until": (today - time::Duration::days(60)).to_string(),
    });
    post(&format!("{uri}/charges"), charge).await;
    Account {
        person,
        mark,
        contact,
        deal,
        book,
    }
}

pub(super) fn every_input(of: &Account) -> Vec<(&'static str, Value)> {
    let mut inputs = vec![
        ("search_contacts", json!({ "text": "cliente" })),
        ("read_contact", json!({ "id": of.contact })),
        ("read_contact_timeline", json!({ "id": of.contact })),
        ("list_follow_ups", json!({})),
        ("list_stages", json!({})),
        ("list_deals", json!({ "customer": "cliente" })),
        ("read_deal", json!({ "id": of.deal })),
    ];
    inputs.extend(finance_inputs(&of.book));
    inputs
}

#[sqlx::test(migrations = false)]
async fn between_two_alike_accounts_no_tool_shows_the_other_one(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let (ana, bia) = (Person::ana(&pool).await, Person::bia(&pool, "owner").await);
    let ana = account(&pool, &web, ana, "Azul").await;
    let bia = account(&pool, &web, bia, "Verde").await;
    let api = api(&pool);
    for (own, other) in [(&ana, &bia), (&bia, &ana)] {
        let chat = chat_of(&pool, &own.person).await;
        let mut asked = BTreeSet::new();
        for (tool, input) in every_input(own) {
            let answer = ask(&api, &chat, tool, input).await.unwrap();
            let text = answer.to_string();
            for hidden in [other.mark, &other.contact, &other.deal, &other.book] {
                assert!(!text.contains(hidden), "{tool} {text}");
            }
            if !["list_stages", "read_monthly_totals"].contains(&tool) {
                assert!(text.contains(own.mark), "{tool} {text}");
            }
            if let Some(total) = answer.get("total")
                && tool != "read_contact_timeline"
            {
                assert_eq!(total, &json!(1), "{tool}");
            }
            asked.insert(tool);
        }
        assert_eq!(asked, catalog().iter().map(|tool| tool.name).collect());
        for (tool, input) in every_input(other) {
            if input.get("id").or(input.get("book_id")).is_some() {
                let answer = ask(&api, &chat, tool, input).await;
                assert!(matches!(answer, Err(UseCaseError::NotFound(_))), "{tool}");
            }
        }
        for (tool, rows, input) in [
            (
                "list_deals",
                "deals",
                json!({ "contact_id": other.contact }),
            ),
            (
                "list_follow_ups",
                "follow_ups",
                json!({ "contact_id": other.contact }),
            ),
            (
                "list_follow_ups",
                "follow_ups",
                json!({ "deal_id": other.deal }),
            ),
        ] {
            match ask(&api, &chat, tool, input).await {
                Ok(answer) => assert_eq!(answer[rows], json!([]), "{tool}"),
                Err(refused) => assert!(matches!(refused, UseCaseError::NotFound(_)), "{tool}"),
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_member_without_the_book_finds_nothing_of_it(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let workspace_id = ana.workspace_id;
    let ana = account(&pool, &web, ana, "Azul").await;
    let mut bia = Person::bia(&pool, "finance").await;
    sqlx::query("UPDATE auth.members SET workspace_id = $1 WHERE user_id = $2")
        .bind(workspace_id)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    bia.workspace_id = workspace_id;
    bia.sign_in(&web).await;
    let (api, chat) = (api(&pool), chat_of(&pool, &bia).await);
    for (tool, input) in finance_inputs(&ana.book) {
        let needs_the_book = input.get("book_id").is_some();
        match ask(&api, &chat, tool, input).await {
            Ok(answer) => {
                assert!(!needs_the_book, "{tool}");
                assert!(!answer.to_string().contains(ana.mark), "{tool} {answer}");
                let rows = answer.get("books").or(answer.get("notices"));
                assert_eq!(rows, Some(&json!([])), "{tool}");
            }
            Err(refused) => {
                assert!(needs_the_book, "{tool}");
                assert!(matches!(refused, UseCaseError::NotFound(_)), "{tool}");
            }
        }
    }
    for (tool, input) in every_input(&ana).into_iter().take(7) {
        let refused = ask(&api, &chat, tool, input).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)), "{tool}");
    }
}
