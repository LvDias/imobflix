use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::Actor;
use time::macros::date;
use uuid::Uuid;

use super::PositionDesk;
use super::register::{RegisterPositionRequest, RegisterPositionUseCase};
use super::remove::{RemovePositionRequest, RemovePositionUseCase};
use super::scene::{Scene, field, status};
use super::update::{UpdatePositionRequest, UpdatePositionUseCase};
use crate::application::position_data::PositionData;
use crate::application::repositories::fakes::InMemoryPositionRepository;
use crate::application::usecases::asset::list::{ListAssetsRequest, ListAssetsUseCase};
use crate::application::usecases::card_debt::list::{ListCardDebtsRequest, ListCardDebtsUseCase};
use crate::application::usecases::card_debt::simulate_payoff::{
    SimulatePayoffRequest, SimulatePayoffUseCase,
};
use crate::enterprise::entities::{
    AssetData, BookCatalog, BookRecord, CardDebtData, LoanData, Payoff,
};
use crate::enterprise::value_objects::{Amount, BillingDay};
use crate::test_support::{actor, asset_data, card_debt_data, cents, loan_data, owner};

async fn refuses_who_cannot_open_the_book<D: PositionData>(data: D) {
    let scene = Scene::new();
    let positions = Arc::new(InMemoryPositionRepository::default());
    let desk = scene.desk(positions.clone());
    let record = scene.register(&desk, data.clone()).await.unwrap();
    let change = async |who: &Actor, book_id: Uuid, id: Uuid, version: i32| {
        let update = UpdatePositionRequest {
            book_id,
            id,
            version,
            data: data.clone(),
        };
        let remove = RemovePositionRequest {
            book_id,
            id,
            version,
        };
        let register = RegisterPositionUseCase::new(desk.clone());
        let update_use_case = UpdatePositionUseCase::new(desk.clone());
        let remove_use_case = RemovePositionUseCase::new(desk.clone());
        (
            register_status(&register, who, book_id, &data).await,
            status(update_use_case.handle(who, update).await),
            status(remove_use_case.handle(who, remove).await),
        )
    };
    let book_id = scene.book_id();
    let personal = scene.personal.book.book_id;
    for who in [&scene.outsider, &owner(Uuid::now_v7())] {
        assert_eq!(change(who, book_id, record.id(), 1).await, (404, 404, 404));
    }
    let no_access = actor(scene.owner.workspace_id(), &[]);
    let refused = change(&no_access, book_id, record.id(), 1).await;
    assert_eq!(refused, (403, 403, 403));
    let stale = change(&scene.owner, book_id, record.id(), 2).await;
    assert_eq!((stale.1, stale.2), (409, 409));
    let elsewhere = change(&scene.owner, personal, record.id(), 1).await;
    assert_eq!((elsewhere.1, elsewhere.2), (404, 404));
    assert!(positions.records().contains(&record));
}

async fn register_status<D: PositionData>(
    use_case: &RegisterPositionUseCase<D>,
    who: &Actor,
    book_id: Uuid,
    data: &D,
) -> u16 {
    let request = RegisterPositionRequest {
        book_id,
        action_id: Uuid::now_v7(),
        data: data.clone(),
    };
    match use_case.handle(who, request).await {
        Ok(_) => 201,
        Err(error) => error.status().as_u16(),
    }
}

#[tokio::test]
async fn debts_loans_and_assets_exist_only_for_who_opens_their_book() {
    refuses_who_cannot_open_the_book(card_debt_data()).await;
    refuses_who_cannot_open_the_book(loan_data()).await;
    refuses_who_cannot_open_the_book(asset_data(100)).await;
}

#[tokio::test]
async fn a_repeated_action_registers_once_and_only_in_its_book() {
    let scene = Scene::new();
    let assets = Arc::new(InMemoryPositionRepository::default());
    let use_case = RegisterPositionUseCase::new(scene.desk(assets.clone()));
    let action_id = Uuid::now_v7();
    let register = async |book_id| {
        let request = RegisterPositionRequest {
            book_id,
            action_id,
            data: asset_data(100),
        };
        use_case.handle(&scene.owner, request).await
    };
    let first = register(scene.book_id()).await.unwrap().data.record;
    let again = register(scene.book_id()).await.unwrap().data.record;
    assert_eq!(first, again);
    assert_eq!(assets.records(), [first]);
    assert_eq!(assets.events().len(), 1);
    assert_eq!(status(register(scene.personal.book.book_id).await), 404);
}

async fn update<D: PositionData>(
    scene: &Scene,
    desk: &PositionDesk<D>,
    before: &BookRecord<D>,
    data: D,
) -> Result<BookRecord<D>, shared_kernel::UseCaseError> {
    let request = UpdatePositionRequest {
        book_id: before.book_id(),
        id: before.id(),
        version: before.version(),
        data,
    };
    let use_case = UpdatePositionUseCase::new(desk.clone());
    Ok(use_case.handle(&scene.owner, request).await?.data.record)
}

#[tokio::test]
async fn a_change_keeps_the_external_reference_and_records_only_what_changed() {
    let scene = Scene::new();
    let assets = Arc::new(InMemoryPositionRepository::default());
    let desk = scene.desk(assets.clone());
    let data = AssetData {
        external_reference: Some("linha 7".into()),
        ..asset_data(100)
    };
    let before = scene.register(&desk, data).await.unwrap();
    let same = update(&scene, &desk, &before, asset_data(100)).await;
    assert_eq!(same.unwrap(), before);
    assert_eq!(assets.events().len(), 1);

    let data = AssetData {
        note: Some("texto privado".into()),
        ..asset_data(250)
    };
    let after = update(&scene, &desk, &before, data).await.unwrap();
    assert_eq!(after.version(), 2);
    let reference = after.data().external_reference.as_deref();
    assert_eq!(reference, Some("linha 7"));
    let event = &assets.events()[1];
    assert_eq!(event.payload["entity"], "finance.asset");
    assert_eq!(
        event.payload["changes"],
        json!({ "value_cents": [100, 250], "note": { "changed": true } })
    );
    let far = AssetData {
        valued_on: date!(2200 - 01 - 01),
        ..asset_data(1)
    };
    let refused = update(&scene, &desk, &after, far).await;
    assert_eq!(field(refused).as_deref(), Some("valued_on"));
}

async fn never_records_the_texts<D: PositionData>(before: D, after: D, changes: Value) {
    let scene = Scene::new();
    let positions = Arc::new(InMemoryPositionRepository::default());
    let desk = scene.desk(positions.clone());
    let before = scene.register(&desk, before).await.unwrap();
    let after = update(&scene, &desk, &before, after).await.unwrap();
    let request = RemovePositionRequest {
        book_id: after.book_id(),
        id: after.id(),
        version: after.version(),
    };
    let use_case = RemovePositionUseCase::new(desk);
    use_case.handle(&scene.owner, request).await.unwrap();
    let events = positions.events();
    assert_eq!(events.len(), 3);
    for event in [&events[0], &events[2]] {
        let changes = &event.payload["changes"];
        assert_eq!(changes["name"], json!({ "changed": true }));
        assert_eq!(changes["external_reference"], json!({ "changed": true }));
    }
    assert_eq!(events[1].payload["changes"], changes);
    for event in events {
        assert!(!event.payload.to_string().contains("Pessoa"));
    }
}

#[tokio::test]
async fn the_audit_of_a_debt_a_loan_and_an_asset_keeps_their_values_and_not_their_texts() {
    let [name, new_name] = ["Pessoa Inventada", "Outra Pessoa"].map(String::from);
    let external_reference = Some("Recibo de Pessoa Inventada".to_string());
    let debt = CardDebtData {
        name: name.clone(),
        external_reference: external_reference.clone(),
        ..card_debt_data()
    };
    let changed = CardDebtData {
        name: new_name.clone(),
        balance: cents(1),
        ..debt.clone()
    };
    let changes = json!({ "name": { "changed": true }, "balance_cents": [320_000, 1] });
    never_records_the_texts(debt, changed, changes).await;

    let loan = LoanData {
        name: name.clone(),
        external_reference: external_reference.clone(),
        ..loan_data()
    };
    let changed = LoanData {
        name: new_name.clone(),
        installment: cents(1),
        ..loan.clone()
    };
    let changes = json!({ "name": { "changed": true }, "installment_cents": [125_000, 1] });
    never_records_the_texts(loan, changed, changes).await;

    let asset = AssetData {
        name,
        external_reference,
        ..asset_data(100)
    };
    let changed = AssetData {
        name: new_name,
        value: cents(1),
        ..asset.clone()
    };
    let changes = json!({ "name": { "changed": true }, "value_cents": [100, 1] });
    never_records_the_texts(asset, changed, changes).await;
}

#[tokio::test]
async fn a_loan_keeps_its_original_day_until_another_date_is_typed() {
    let scene = Scene::new();
    let desk = scene.desk(Arc::new(InMemoryPositionRepository::default()));
    let day = |day| Some(BillingDay::new("due_day", day).unwrap());
    let on = |next_due_on, due_day| LoanData {
        next_due_on,
        due_day,
        ..loan_data()
    };
    let before = scene
        .register(&desk, on(date!(2026 - 02 - 28), day(31)))
        .await
        .unwrap();
    let renamed = LoanData {
        name: "Outro nome".into(),
        ..on(date!(2026 - 02 - 28), None)
    };
    let renamed = update(&scene, &desk, &before, renamed).await.unwrap();
    assert_eq!(renamed.data().due_day, day(31));
    let typed = on(date!(2026 - 02 - 28), day(28));
    let typed = update(&scene, &desk, &renamed, typed).await.unwrap();
    assert_eq!(typed.data().due_day, day(28));
    let moved = update(&scene, &desk, &typed, on(date!(2026 - 03 - 05), None)).await;
    assert_eq!(moved.unwrap().data().due_day, day(5));
}

#[tokio::test]
async fn a_debt_takes_an_active_card_of_its_book_and_keeps_one_removed_later() {
    let scene = Scene::new();
    let desk = scene.desk(Arc::new(InMemoryPositionRepository::default()));
    let with_card = |card_id| CardDebtData {
        card_id: Some(card_id),
        ..card_debt_data()
    };
    let foreign = scene.register(&desk, with_card(scene.personal.card)).await;
    assert_eq!(field(foreign).as_deref(), Some("card"));
    let action_id = Uuid::now_v7();
    let send = async || {
        let request = RegisterPositionRequest {
            book_id: scene.book_id(),
            action_id,
            data: with_card(scene.company.card),
        };
        let use_case = RegisterPositionUseCase::new(desk.clone());
        use_case.handle(&scene.owner, request).await
    };
    let debt = send().await.unwrap().data.record;

    let card = &scene.company.book.cards[0];
    scene.entries.set_catalog(BookCatalog {
        cards: vec![BookRecord::restore(
            card.id(),
            card.workspace_id(),
            card.book_id(),
            card.data().clone(),
            2,
            true,
        )],
        ..scene.company.book.clone()
    });
    let refused = scene.register(&desk, with_card(scene.company.card)).await;
    assert_eq!(field(refused).as_deref(), Some("card"));
    assert_eq!(send().await.unwrap().data.record, debt);
    let kept = CardDebtData {
        balance: cents(1),
        ..with_card(scene.company.card)
    };
    let kept = update(&scene, &desk, &debt, kept).await.unwrap();
    let listed = ListCardDebtsUseCase::new(desk)
        .handle(
            &scene.owner,
            ListCardDebtsRequest {
                book_id: scene.book_id(),
            },
        )
        .await
        .unwrap();
    assert_eq!(listed.data[0].record, kept);
    assert_eq!(listed.data[0].card.as_ref(), Some(&card.data().name));
}

#[tokio::test]
async fn the_lists_come_in_order_with_their_total_and_only_to_who_opens_the_book() {
    let scene = Scene::new();
    let assets = scene.desk(Arc::new(InMemoryPositionRepository::default()));
    for value in [100, 300, 200] {
        scene.register(&assets, asset_data(value)).await.unwrap();
    }
    let request = || ListAssetsRequest {
        book_id: scene.book_id(),
    };
    let use_case = ListAssetsUseCase::new(assets);
    let listed = use_case.handle(&scene.owner, request()).await.unwrap();
    let values: Vec<i64> = listed
        .data
        .iter()
        .map(|asset| asset.data().value.cents())
        .collect();
    assert_eq!((values, listed.total), (vec![300, 200, 100], 600));
    let refused = use_case.handle(&scene.outsider, request()).await;
    assert_eq!(status(refused), 404);

    let debts = scene.desk(Arc::new(InMemoryPositionRepository::default()));
    let use_case = ListCardDebtsUseCase::new(debts);
    let request = ListCardDebtsRequest {
        book_id: scene.book_id(),
    };
    assert_eq!(status(use_case.handle(&scene.outsider, request).await), 404);
}

#[tokio::test]
async fn a_simulation_saves_nothing_and_refuses_a_negative_extra() {
    let scene = Scene::new();
    let debts = Arc::new(InMemoryPositionRepository::default());
    let desk = scene.desk(debts.clone());
    scene.register(&desk, card_debt_data()).await.unwrap();
    let use_case = SimulatePayoffUseCase::new(desk);
    let simulate = async |who: &Actor, extra| {
        let request = SimulatePayoffRequest {
            book_id: scene.book_id(),
            extra,
        };
        use_case.handle(who, request).await
    };
    let simulation = simulate(&scene.owner, Amount::MAX_CENTS)
        .await
        .unwrap()
        .data;
    let first_month = Payoff {
        months: 1,
        interest: 40_000,
    };
    assert_eq!(simulation.with_extra.total(), Some(first_month));
    let nothing = simulate(&scene.owner, 0)
        .await
        .unwrap()
        .data
        .saving
        .unwrap();
    assert_eq!((nothing.months, nothing.interest), (0, 0));
    for extra in [-1, Amount::MAX_CENTS + 1] {
        let refused = simulate(&scene.owner, extra).await;
        assert_eq!(field(refused).as_deref(), Some("extra"));
    }
    assert_eq!(status(simulate(&scene.outsider, 0).await), 404);
    assert_eq!(debts.events().len(), 1);
}
