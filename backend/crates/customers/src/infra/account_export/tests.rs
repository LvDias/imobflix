use std::collections::BTreeSet;

use shared_kernel::clock;
use sqlx::PgPool;

use super::*;
use crate::enterprise::value_objects::StageKind;
use crate::infra::database::stages;
use crate::test_support::{encryption, full_contact_data, insert_contact, insert_deal};

async fn ask_to_erase(pool: &PgPool, contact: &Contact) {
    sqlx::query(
        "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, \
         requested_by_member_id, requested_by_user_id, reason, created_at, contest_until) \
         VALUES (gen_random_uuid(), $1, $2, 'contact', gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), \
         'Pediu', now(), current_date + 7)",
    )
    .bind(contact.workspace_id())
    .bind(contact.id())
    .execute(pool)
    .await
    .unwrap();
}

fn text(value: &str) -> Cell {
    value.into()
}

fn names(page: &SheetPage) -> Vec<Cell> {
    page.rows.iter().map(|row| row[0].clone()).collect()
}

#[test]
fn the_document_and_the_rg_go_masked_and_each_cell_is_under_its_column() {
    let contact = Contact::new(Uuid::now_v7(), full_contact_data(), clock::now()).unwrap();
    let row = contact_row(&contact, Some("VIP".into()));
    assert_eq!(row.len(), CONTACT_COLUMNS.len());
    let cell = |column: &str| {
        let at = CONTACT_COLUMNS.iter().position(|name| *name == column);
        row[at.unwrap()].clone()
    };
    for (column, value) in [
        ("Tipo", "Pessoa"),
        ("WhatsApp", "(62) 90000-0001"),
        ("Documento", "CPF"),
        ("Número do documento (só o final)", "•••25"),
        ("RG (só o final)", "•••67"),
        ("CEP", "74000-000"),
        ("Perfis", "Comprador, Investidor"),
        ("Etiquetas", "VIP"),
        ("Base legal", "Procedimentos para contrato"),
        ("Observações", "Prefere manhã"),
    ] {
        assert_eq!(cell(column), text(value), "{column}");
    }
    let everything = format!("{row:?}");
    assert!(!everything.contains("52998224725") && !everything.contains("1234567"));
}

#[test]
fn a_phone_and_a_zip_code_keep_what_a_spreadsheet_would_change() {
    for (stored, written) in [
        ("+5562987650001", "(62) 98765-0001"),
        ("+556232110001", "(62) 3211-0001"),
        ("+14155550100", "+14155550100"),
        ("", ""),
    ] {
        assert_eq!(phone(stored), written);
    }
    assert_eq!(zip_code("01310100"), "01310-100");
    assert_eq!(masked("123"), "•••");
}

#[sqlx::test(migrations = "./migrations")]
async fn who_was_erased_or_asked_to_be_is_neither_a_row_nor_a_name(pool: PgPool) {
    let account = Uuid::now_v7();
    let ana = insert_contact(&pool, account, "Ana Fica").await;
    let bia = insert_contact(&pool, account, "Bia Pediu").await;
    let caio = insert_contact(&pool, account, "Caio Apagado").await;
    let other = Uuid::now_v7();
    let duda = insert_contact(&pool, other, "Duda Alheia").await;
    insert_deal(&pool, &[&duda]).await;
    insert_deal(&pool, &[&ana]).await;
    insert_deal(&pool, &[&ana, &bia]).await;
    sqlx::query(
        "UPDATE customers.deals SET description = 'Fala de alguém', \
         property_title = 'Casa de alguém', external_reference = 'Pasta de alguém'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let before = clock::now() + Duration::MINUTE;
    assert!(!somebody_left_since(&pool, account, before).await.unwrap());
    let started = clock::now();
    ask_to_erase(&pool, &bia).await;
    assert!(somebody_left_since(&pool, account, started).await.unwrap());
    assert!(!somebody_left_since(&pool, other, started).await.unwrap());
    sqlx::query(
        "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() WHERE id = $1",
    )
    .bind(caio.id())
    .execute(&pool)
    .await
    .unwrap();

    let encryption = encryption();
    let contacts = contact_sheet(&pool, &encryption, account, None);
    let contacts = contacts.await.unwrap();
    assert_eq!(names(&contacts), [text("Ana Fica")]);
    assert_eq!(contacts.next, None);
    assert_eq!(contacts_left_out(&pool, account).await.unwrap(), 1);

    let deals = deal_sheet(&pool, account, None).await.unwrap();
    let shown: Vec<_> = deals
        .rows
        .iter()
        .map(|row| {
            assert_eq!(row.len(), DEAL_COLUMNS.len());
            [2, 7, 17, 18, 19].map(|column| row[column].clone())
        })
        .collect();
    let hidden = text("Ana Fica, Cliente fora do arquivo");
    assert_eq!(
        shown,
        [
            [
                text("Casa de alguém"),
                text("Ana Fica"),
                text("Pasta de alguém"),
                text("Fala de alguém"),
                Cell::Empty,
            ],
            [Cell::Empty, hidden, Cell::Empty, Cell::Empty, text("Sim")],
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_rental_says_its_funnel_and_reads_in_its_own_words(pool: PgPool) {
    let account = Uuid::now_v7();
    let ana = insert_contact(&pool, account, "Ana Aluga").await;
    insert_deal(&pool, &[&ana]).await;
    let [rented, lost] = [
        insert_deal(&pool, &[&ana]).await,
        insert_deal(&pool, &[&ana]).await,
    ];
    let mut conn = pool.acquire().await.unwrap();
    let stages = stages::list(&mut conn, account, true).await.unwrap();
    for (deal, kind, ending) in [
        (
            &rented,
            StageKind::Closed,
            "closing_id = id, closed_on = current_date",
        ),
        (
            &lost,
            StageKind::Lost,
            "lost_on = current_date, loss_reason = 'bought_elsewhere'",
        ),
    ] {
        let stage = stages
            .iter()
            .find(|stage| stage.funnel() == FunnelKind::Rent && stage.kind() == kind)
            .unwrap();
        let sql = format!("UPDATE customers.deals SET stage_id = $2, {ending} WHERE id = $1");
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(deal.id())
            .bind(stage.id())
            .execute(&pool)
            .await
            .unwrap();
    }

    let page = deal_sheet(&pool, account, None).await.unwrap();
    let shown: Vec<_> = page
        .rows
        .iter()
        .map(|row| (row[0].clone(), row[1].clone(), row[16].clone()))
        .collect();
    assert_eq!(
        shown,
        [
            (text("Venda"), text("Novo"), Cell::Empty),
            (text("Aluguel"), text("Alugado"), Cell::Empty),
            (
                text("Aluguel"),
                text("Perdido"),
                text("Alugou com outra pessoa")
            ),
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_pages_follow_one_another_without_a_gap(pool: PgPool) {
    let account = Uuid::now_v7();
    insert_contact(&pool, account, "Primeira").await;
    sqlx::query(
        "INSERT INTO customers.contacts (id, workspace_id, version, contact_type, name, whatsapp, profiles, \
         first_contact_on, legal_basis, created_at, updated_at) \
         SELECT gen_random_uuid(), workspace_id, 1, contact_type, 'Pessoa ' || n, whatsapp, profiles, \
         first_contact_on, legal_basis, now(), now() \
         FROM customers.contacts CROSS JOIN generate_series(1, 500) AS n",
    )
    .execute(&pool)
    .await
    .unwrap();

    let first = contact_sheet(&pool, &encryption(), account, None)
        .await
        .unwrap();
    assert_eq!(first.rows.len(), 500);
    let second = contact_sheet(&pool, &encryption(), account, first.next)
        .await
        .unwrap();
    assert_eq!((second.rows.len(), second.next), (1, None));
    assert!(!names(&first).contains(&names(&second)[0]));
}

/// The request is a row of the agency, about the customer that the broker brought to this account.
#[sqlx::test(migrations = "./migrations")]
async fn who_asked_the_agency_they_came_from_stays_out_too(pool: PgPool) {
    let account = Uuid::now_v7();
    insert_contact(&pool, account, "Ana Fica").await;
    let bia = insert_contact(&pool, account, "Bia Pediu").await;
    let [agency, departure, package, original] = std::array::from_fn(|_| Uuid::now_v7());
    for sql in [
        "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
         SELECT $2, $1, $2, $2, $2, now() WHERE num_nonnulls($3, $4, $5, $6) = 4",
        "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, checked_at, arrived_at) \
         SELECT $3, $1, $2, $4, now(), now() WHERE num_nonnulls($5, $6) = 2",
        "INSERT INTO customers.arrivals (workspace_id, contact_id, package_id, arrived_at, changes, missing_files, \
         files_may_name_others) \
         SELECT $5, $6, $3, now(), '{}', '{}', false WHERE num_nonnulls($1, $2, $4) = 3",
    ] {
        sqlx::query(sql)
            .bind(agency)
            .bind(departure)
            .bind(package)
            .bind(original)
            .bind(account)
            .bind(bia.id())
            .execute(&pool)
            .await
            .unwrap();
    }
    let started = clock::now();
    let page = contact_sheet(&pool, &encryption(), account, None)
        .await
        .unwrap();
    assert_eq!(page.rows.len(), 2);
    assert!(!somebody_left_since(&pool, account, started).await.unwrap());

    sqlx::query(
        "INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, \
         recorded_by_member_id, recorded_by_user_id, created_at, answer_until) \
         VALUES (gen_random_uuid(), $1, $2, $3, 'erasure', $2, $2, now(), current_date + 10)",
    )
    .bind(agency)
    .bind(departure)
    .bind(original)
    .execute(&pool)
    .await
    .unwrap();

    let page = contact_sheet(&pool, &encryption(), account, None)
        .await
        .unwrap();
    assert_eq!(names(&page), [text("Ana Fica")]);
    assert_eq!(contacts_left_out(&pool, account).await.unwrap(), 1);
    assert!(somebody_left_since(&pool, account, started).await.unwrap());
}

/// docs/product/account-export.md, criterion 17. What a person would miss is also named in `LEIA-ME.txt`.
#[sqlx::test(migrations = "./migrations")]
async fn every_table_is_in_the_file_or_was_left_out_on_purpose(pool: PgPool) {
    const IN_THE_FILE: &str = "contact_labels contacts deal_parties deals labels stages";
    const LEFT_OUT: &str = "activities arrivals broker_requests closing_owners confirmed_erasures contact_data_facts \
        contact_documents contract_templates deal_assignees deal_checklist_items deal_labels departure_commissions \
        departure_contacts departure_contests departure_deals departure_fields departure_files departure_follow_ups \
        departure_losses departure_package_deals departure_package_fields departure_package_files departure_packages \
        departure_referrals departure_requests departure_settlements departure_wait_emails departures erased_accounts \
        erasure_closings erasure_request_emails erasure_requests follow_ups hold_facts lead_form_consents lead_forms \
        lead_submissions leads owner_notice_emails owner_notices ownership_requests property_searches referrals \
        site_lead_notices";
    let found: Vec<String> = sqlx::query_scalar(
        "SELECT tablename::text FROM pg_tables WHERE schemaname = 'customers' AND tablename NOT LIKE '\\_%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let found: BTreeSet<&str> = found.iter().map(String::as_str).collect();
    let decided = IN_THE_FILE.split_whitespace();
    let decided: BTreeSet<&str> = decided.chain(LEFT_OUT.split_whitespace()).collect();
    assert_eq!(found, decided);
}
