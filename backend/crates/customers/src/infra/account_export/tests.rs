use shared_kernel::clock;
use sqlx::PgPool;

use super::*;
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
    sqlx::query("UPDATE customers.deals SET description = 'Fala de alguém'")
        .execute(&pool)
        .await
        .unwrap();
    let before = clock::now() + Duration::MINUTE;
    assert!(!somebody_left_since(&pool, account, before).await.unwrap());
    let started = clock::now();
    ask_to_erase(&pool, &bia).await;
    assert!(somebody_left_since(&pool, account, started).await.unwrap());
    assert!(!somebody_left_since(&pool, other, started).await.unwrap());
    sqlx::query("UPDATE customers.contacts SET anonymized_at = now() WHERE id = $1")
        .bind(caio.id())
        .execute(&pool)
        .await
        .unwrap();

    let contacts = contact_sheet(&pool, &encryption(), account, None);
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
            (row[6].clone(), row[17].clone(), row[18].clone())
        })
        .collect();
    let hidden = text("Ana Fica, Cliente fora do arquivo");
    assert_eq!(
        shown,
        [
            (text("Ana Fica"), text("Fala de alguém"), Cell::Empty),
            (hidden, Cell::Empty, text("Sim")),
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
