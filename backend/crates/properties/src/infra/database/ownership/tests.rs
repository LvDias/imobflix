use serde_json::{Map, Value};
use shared_kernel::clock;
use sqlx::PgPool;

use super::*;
use crate::test_support::migrated;

/// Of a property that nobody else owns, once the person is anonymized (criterion 20).
const STAYS: [&str; 19] = [
    "action_id",
    "belongs_to",
    "captor_member_id",
    "category",
    "city",
    "code_number",
    "created_at",
    "deleted_at",
    "id",
    "leaving_since",
    "photos_version",
    "purpose",
    "registered_by_member_id",
    "removed_by_member_id",
    "rent_cents",
    "sale_price_cents",
    "state",
    "transferred_at",
    "workspace_id",
];
const CHANGES: [&str; 7] = [
    "anonymized_at",
    "search_text",
    "status",
    "title",
    "title_is_manual",
    "updated_at",
    "version",
];
const ERASED: [&str; 32] = [
    "accepts_exchange",
    "accepts_financing",
    "available_from",
    "bathrooms",
    "bedrooms",
    "block",
    "built_in",
    "complement",
    "condominium_fee_cents",
    "condominium_name",
    "description",
    "district",
    "floor",
    "floors",
    "furnished",
    "guarantees",
    "parking_spaces",
    "private_area",
    "private_bathroom",
    "private_notes",
    "property_tax_cents",
    "property_tax_period",
    "reference_points",
    "registry_number",
    "registry_number_hash",
    "rooms",
    "street",
    "street_number",
    "suites",
    "total_area",
    "unit",
    "zip_code",
];

const EXPORTED: [&str; 25] = [
    "block",
    "category",
    "city",
    "code_number",
    "complement",
    "condominium_fee_cents",
    "condominium_name",
    "deleted_at",
    "description",
    "district",
    "private_notes",
    "property_tax_cents",
    "property_tax_period",
    "purpose",
    "reference_points",
    "registry_number",
    "rent_cents",
    "sale_price_cents",
    "state",
    "status",
    "street",
    "street_number",
    "title",
    "unit",
    "zip_code",
];
const FEATURE: &str = "a feature of the building, which criterion 19 does not list";
const TERMS: &str = "a term of the offer, which criterion 19 does not list";
const DEPARTURE: &str = "when the broker left with it, not the owner";
const INTERNAL: &str = "of the system, and says nothing about the owner";
const TEAM: &str = "who works in the account, not the owner";
const NOT_EXPORTED: [(&str, &str); 33] = [
    ("accepts_exchange", TERMS),
    ("accepts_financing", TERMS),
    ("action_id", INTERNAL),
    (
        "anonymized_at",
        "an anonymized property has no owner to export",
    ),
    ("available_from", TERMS),
    ("bathrooms", FEATURE),
    ("bedrooms", FEATURE),
    (
        "belongs_to",
        "an arrangement between the agency and the broker, not the owner",
    ),
    ("built_in", FEATURE),
    ("captor_member_id", TEAM),
    ("created_at", INTERNAL),
    ("floor", FEATURE),
    ("floors", FEATURE),
    ("furnished", FEATURE),
    ("guarantees", TERMS),
    ("id", INTERNAL),
    ("leaving_since", DEPARTURE),
    ("parking_spaces", FEATURE),
    (
        "photos_version",
        "a counter of the order of the photos, and says nothing about the owner",
    ),
    ("private_area", FEATURE),
    ("private_bathroom", FEATURE),
    ("registered_by_member_id", TEAM),
    (
        "registry_number_hash",
        "only for the search, the number itself is exported",
    ),
    ("removed_by_member_id", TEAM),
    ("rooms", FEATURE),
    ("search_text", "made of the title and the condominium"),
    ("suites", FEATURE),
    ("title_is_manual", INTERNAL),
    ("total_area", FEATURE),
    ("transferred_at", DEPARTURE),
    ("updated_at", INTERNAL),
    ("version", INTERNAL),
    ("workspace_id", INTERNAL),
];

async fn insert(conn: &mut PgConnection, account: Uuid, code: i32) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO properties.properties (id, workspace_id, action_id, code_number, \
         registered_by_member_id, purpose, category, status, title, title_is_manual, \
         sale_price_cents, accepts_financing, accepts_exchange, rent_cents, guarantees, \
         available_from, condominium_fee_cents, property_tax_cents, property_tax_period, \
         private_area, total_area, bedrooms, suites, bathrooms, parking_spaces, rooms, floors, \
         floor, built_in, furnished, private_bathroom, condominium_name, state, city, district, \
         zip_code, street, street_number, complement, block, unit, reference_points, description, \
         private_notes, registry_number, registry_number_hash, version, created_at, updated_at, \
         deleted_at, removed_by_member_id, belongs_to, captor_member_id, leaving_since, \
         transferred_at) \
         VALUES ($1, $2, $1, $3, $1, 'sale_and_rent', 'apartment', 'reserved', 'Reservado', true, \
         100, true, true, 200, '{deposit}', '2026-01-01', 1, 1, 'monthly', 1, 1, 2, 1, 1, 1, 1, 1, \
         1, 2000, true, true, 'Reservado', 'GO', 'Goiânia', 'Reservado', '74000000', 'Reservado', \
         '1', 'Reservado', 'R', '1', '{Reservado}', 'Reservado', 'Reservado', 'x', 'x', 4, now(), \
         now(), now(), $1, 'captor', $1, now(), now())",
    )
    .bind(id)
    .bind(account)
    .bind(code)
    .execute(conn)
    .await
    .unwrap();
    id
}

async fn link(conn: &mut PgConnection, account: Uuid, property_id: Uuid, contact_id: Uuid) {
    sqlx::query("INSERT INTO properties.owners VALUES ($1, $2, $3, $1, now())")
        .bind(account)
        .bind(property_id)
        .bind(contact_id)
        .execute(conn)
        .await
        .unwrap();
}

async fn row(conn: &mut PgConnection, id: Uuid) -> Map<String, Value> {
    let row: Value =
        sqlx::query_scalar("SELECT to_jsonb(p) FROM properties.properties p WHERE id = $1")
            .bind(id)
            .fetch_one(conn)
            .await
            .unwrap();
    row.as_object().unwrap().clone()
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        _ => false,
    }
}

#[sqlx::test(migrations = false)]
async fn every_column_was_looked_at_by_the_erasure_of_an_owner(pool: PgPool) {
    migrated(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    let conn = &mut *conn;
    let (account, ana, bia) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let alone = insert(conn, account, 1).await;
    let shared = insert(conn, account, 2).await;
    let of_bia = insert(conn, account, 3).await;
    for (id, contact_id) in [(alone, ana), (shared, ana), (shared, bia), (of_bia, bia)] {
        link(conn, account, id, contact_id).await;
    }
    let before = [
        row(conn, alone).await,
        row(conn, shared).await,
        row(conn, of_bia).await,
    ];
    let mut columns: Vec<&str> = before[0].keys().map(String::as_str).collect();
    columns.sort_unstable();
    let mut decided = [&STAYS[..], &CHANGES, &ERASED].concat();
    decided.sort_unstable();
    assert_eq!(
        columns, decided,
        "decide what the anonymization does with it"
    );
    let filled = before[0].iter().filter(|(_, value)| !is_empty(value));
    assert_eq!(filled.count(), columns.len() - 1);

    let elsewhere = erase_owner(conn, Uuid::now_v7(), ana, clock::now()).await;
    assert!(elsewhere.unwrap().ids.is_empty());
    let erased = erase_owner(conn, account, ana, clock::now()).await.unwrap();
    assert_eq!(erased.ids, [alone]);

    let after = row(conn, alone).await;
    for column in STAYS {
        assert_eq!(after[column], before[0][column], "{column}");
    }
    for column in ERASED {
        assert!(is_empty(&after[column]), "{column}");
    }
    assert_eq!(after["title"], "Apartamento, Goiânia");
    assert_eq!(after["title_is_manual"], false);
    assert_eq!(after["status"], "off_market");
    assert_eq!(after["version"], 5);
    assert!(!is_empty(&after["anonymized_at"]));

    let history: Vec<(Uuid, String, String, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT property_id, kind, from_status, to_status, changed_by_member_id \
         FROM properties.history",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    let [kind, from, to] = ["status_changed", "reserved", "off_market"].map(String::from);
    assert_eq!(history, [(alone, kind, from, to, None)]);

    let mut kept = row(conn, shared).await;
    assert_eq!(kept["version"], 5);
    kept.insert("version".into(), before[1]["version"].clone());
    kept.insert("updated_at".into(), before[1]["updated_at"].clone());
    assert_eq!(kept, before[1]);
    assert_eq!(row(conn, of_bia).await, before[2]);
    let links: Vec<Uuid> = sqlx::query_scalar("SELECT contact_id FROM properties.owners")
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert_eq!(links, [bia, bia]);
}

#[sqlx::test(migrations = false)]
async fn every_column_was_looked_at_by_the_export_of_an_owner(pool: PgPool) {
    migrated(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    let conn = &mut *conn;
    let (account, ana) = (Uuid::now_v7(), Uuid::now_v7());
    let id = insert(conn, account, 1).await;
    link(conn, account, id, ana).await;
    let encryption = Encryption::from_hex(&"02".repeat(32)).unwrap();
    let number = encryption.encrypt(&context(id), "12345").unwrap();
    sqlx::query("UPDATE properties.properties SET registry_number = $2 WHERE id = $1")
        .bind(id)
        .bind(number)
        .execute(&mut *conn)
        .await
        .unwrap();
    let columns = row(conn, id).await;
    let mut columns: Vec<&str> = columns.keys().map(String::as_str).collect();
    columns.sort_unstable();
    let kept_out = NOT_EXPORTED.map(|(column, _)| column);
    let mut decided = [&EXPORTED[..], &kept_out].concat();
    decided.sort_unstable();
    assert_eq!(columns, decided, "decide whether the export has it");

    let exported = export_owned(conn, &encryption, account, ana).await.unwrap();
    assert_eq!(exported[0].registry_number.as_deref(), Some("12345"));
    let exported = format!("{:?}", exported[0]);
    let has = |column: &str| {
        let field = match column {
            "code_number" => "code",
            "deleted_at" => "is_removed",
            other => other,
        };
        exported.contains(&format!(" {field}: "))
    };
    for column in EXPORTED {
        assert!(has(column), "{column}");
    }
    for (column, reason) in NOT_EXPORTED {
        assert!(!has(column), "{column}: {reason}");
    }
}

/// They have ids, dates, prices, status and names of sections, never a text of a person. The
/// photos, with their captions, and the files are erased with the property, and an authorization with
/// the last person who gave it.
///
/// The months of a rental have amounts, dates and ids. Only `rental_month_records.contact_id` is of a person: the
/// landlord of a transfer, who leaves it when they are anonymized. An open request to change side is cancelled with
/// the property, and names only members. A loss names who of the operation decided it. What the site shows, with its own
/// texts, is erased with the property, and its offer in the catalogue is closed with it, with who could see it.
///
/// The text of an ad is erased with the property. Who referred a property, and what was typed about it, leaves
/// `referrals` and `history` when that person is erased and when the property is emptied.
#[sqlx::test(migrations = false)]
async fn every_other_table_was_looked_at_by_the_erasure_of_an_owner(pool: PgPool) {
    migrated(&pool).await;
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name || ': ' || string_agg(column_name::text, ' ' ORDER BY column_name::text) \
         FROM information_schema.columns WHERE table_schema = 'properties' \
         AND table_name NOT IN ('_sqlx_migrations', 'properties') \
         GROUP BY table_name ORDER BY table_name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        tables,
        [
            "ad_texts: body channel property_id source_hash version workspace_id",
            "arrivals: arrived_at authorization_state has_rental_without_party missing_files package_id property_id reviewed_at workspace_id",
            "authorization_events: authorization_id fields has_arrived id kind member_id occurred_at workspace_id",
            "authorization_signers: authorization_id contact_id workspace_id",
            "authorizations: action_id anonymized_signers content_type created_at ended_on ends_on exclusive_until fee_cents fee_percentage file_name given_to id is_exclusive property_id purpose registered_by_member_id sent_at size_bytes starts_on storage_key version workspace_id",
            "catalogue_accesses: epoch epoch_cause offer_id reader_workspace_id workspace_id",
            "catalogue_audiences: offer_id reader_workspace_id workspace_id",
            "catalogue_offer_photos: catalogue_key offer_id photo_id property_id workspace_id",
            "catalogue_offers: audience held_at id offered_at offered_by_member_id partners_authorization_id partners_confirmed_at partners_confirmed_by_member_id partners_file_key property_id restored_from version workspace_id",
            "code_counters: last_number workspace_id",
            "departure_losses: decided_at decided_by departure_id ended_at file_id id property_id reason workspace_id",
            "departure_package_files: arrived_at details id kind of_id package_id sha256 size_bytes storage_key width workspace_id",
            "departure_package_people: contact_id of_id package_id role workspace_id",
            "departure_package_rentals: ended_on package_id rental_id workspace_id",
            "departure_packages: arrived_as arrived_at checked_at content departure_id erased_at id property_id workspace_id",
            "departure_properties: departure_id left_at original_erased_at property_id workspace_id",
            "developers: created_at id name name_key version workspace_id",
            "development_files: content_type created_at development_id file_name id kind sent_by_member_id size_bytes storage_key workspace_id",
            "development_history: changed_at changed_by_member_id development_id floor_plan_id id kind price_list_id sections workspace_id",
            "developments: action_id catalog_version category city complement created_at deleted_at delivery_month description developer_id differentials district id name photos_version private_notes reference_points registered_by_member_id registration_number removed_by_member_id state street street_number updated_at version works workspace_id zip_code",
            "documents: content_type created_at file_name id kind property_id sent_by_member_id size_bytes storage_key workspace_id",
            "floor_plans: action_id added_by_member_id availability bathrooms bedrooms category checked_on created_at deleted_at development_id floors id name name_key parking_spaces photos_version private_area private_bathroom rooms suites total_area version workspace_id",
            "history: changed_at changed_by_member_id from_status has_arrived id kind property_id referral_reason referrer_ids sections to_status workspace_id",
            "owners: contact_id linked_at linked_by_member_id property_id workspace_id",
            "photo_logos: storage_key updated_at version workspace_id",
            "photos: action_id attempts batch_id batch_place caption content_type created_at development_id file_id floor_plan_id id logo_ended logo_started logo_version next_attempt_at position property_id sent_by_member_id sha256 size_bytes status updated_at version_heights version_widths versions_bytes workspace_id",
            "price_changes: changed_at changed_by_member_id from_cents has_arrived id kind property_id to_cents workspace_id",
            "price_list_changes: changed_at changed_by_member_id development_id floor_plan_id from_down_payment_cents from_ends_on from_installment_cents from_price_cents from_starts_on id price_list_id to_down_payment_cents to_ends_on to_installment_cents to_price_cents to_starts_on workspace_id",
            "price_list_prices: development_id down_payment_cents floor_plan_id installment_cents price_cents price_list_id workspace_id",
            "price_lists: action_id created_at development_id ends_on id saved_by_member_id starts_on workspace_id",
            "referrals: invalid_reason invalidated_at note property_id recorded_at recorded_by_member_id referrer_id version workspace_id",
            "rental_adjustments: created_at id new_rent_cents old_rent_cents percentage previous_adjustment_on rental_id starts_on undone_at workspace_id",
            "rental_controls: charged_month condominium_fee created_at first_month property_tax rental_id turned_on_by_member_id updated_at workspace_id",
            "rental_earlier_amounts: amount_cents created_at fee_base fee_percentage from_month has_arrived item member_id payer position rental_id workspace_id",
            "rental_events: adjustment_id ended_on ends_on fields has_arrived id kind member_id occurred_at penalty_cents rental_id workspace_id",
            "rental_files: content_type created_at file_name id kind rental_id sent_by_member_id size_bytes storage_key workspace_id",
            "rental_month_events: action_id has_arrived id kind member_id month new_condominium_fee_cents new_fee_cents new_property_tax_cents new_rent_cents occurred_at old_condominium_fee_cents old_fee_cents old_property_tax_cents old_rent_cents rental_id workspace_id",
            "rental_month_records: action_id amount_cents contact_id created_at happened_on has_arrived id kind late_charges_cents month reason recorded_by_member_id removed_at removed_by_member_id rental_id workspace_id",
            "rental_months: condominium_fee_cents contract_condominium_fee_cents contract_fee_cents contract_property_tax_cents contract_rent_cents created_at due_on fee_cents is_dismissed month property_tax_cents rent_cents rent_receiver rental_id transfer_day version workspace_id",
            "rental_parties: contact_id rental_id role share workspace_id",
            "rentals: action_id adjustment_index agreed_penalty_cents anonymized_parties brokerage_cents condominium_fee_cents created_at due_day ended_on ending_reason ends_on fee_base fee_cents fee_percentage guarantee guarantee_ends_on id is_renewal_dismissed kind next_adjustment_on penalty_cents property_id property_tax_cents registered_by_member_id rent_cents rent_receiver shares_set_at starts_on term_started_on transfer_day version workspace_id",
            "side_requests: answered_at answered_by_member_id belongs_to captor_member_id created_at id property_id requested_by_member_id status workspace_id",
            "site_listing_photos: caption photo_id property_id public_key workspace_id",
            "site_listings: accepts_exchange accepts_financing available_from bathrooms bedrooms built_in category changed_at checked_at checked_by_member_id city code_number condominium_fee_cents description district floors furnished guarantees highlight_position is_checked is_chosen parking_spaces private_area private_bathroom property_id property_tax_cents property_tax_period published_at rent_cents rooms sale_price_cents seen_photo_ids source_text_hash state suites title total_area version workspace_id",
            "unit_history: changed_at changed_by_member_id from_ends_at id kind to_ends_at unit_id workspace_id",
            "unit_reservations: action_id closed_as closed_at created_at deal_id ends_at id reserved_by_member_id unit_id workspace_id",
            "units: action_id added_by_member_id block block_key checked_on created_at deleted_at development_id floor floor_plan_id id number number_key price_cents removed_by_member_id sold_at version workspace_id",
        ],
        "decide what the anonymization does with it"
    );
}

const GIVEN: [&str; 11] = [
    "ended_on",
    "ends_on",
    "exclusive_until",
    "fee_cents",
    "fee_percentage",
    "given_to",
    "is_exclusive",
    "property_id",
    "purpose",
    "sent_at",
    "starts_on",
];
const NOT_GIVEN: [(&str, &str); 11] = [
    ("action_id", INTERNAL),
    ("anonymized_signers", "it says that there was another owner"),
    ("content_type", "of the file, which is only counted"),
    ("created_at", INTERNAL),
    ("file_name", "it may have the name of another owner"),
    ("id", INTERNAL),
    ("registered_by_member_id", TEAM),
    ("size_bytes", "of the file, which is only counted"),
    ("storage_key", INTERNAL),
    ("version", INTERNAL),
    ("workspace_id", INTERNAL),
];

#[sqlx::test(migrations = false)]
async fn every_column_of_an_authorization_was_looked_at_by_the_export(pool: PgPool) {
    migrated(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    let conn = &mut *conn;
    let (account, ana, bia) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let property_id = insert(conn, account, 1).await;
    sqlx::query(
        "WITH given AS (INSERT INTO properties.authorizations (id, workspace_id, property_id, \
         action_id, purpose, given_to, is_exclusive, starts_on, registered_by_member_id, \
         created_at) VALUES ($1, $2, $1, $1, 'sale', 'Corretora', false, '2026-01-01', $1, now())) \
         SELECT 1",
    )
    .bind(property_id)
    .bind(account)
    .execute(&mut *conn)
    .await
    .unwrap();
    for contact_id in [ana, bia] {
        sqlx::query("INSERT INTO properties.authorization_signers VALUES ($1, $2, $3)")
            .bind(account)
            .bind(property_id)
            .bind(contact_id)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    let mut columns: Vec<String> = sqlx::query_scalar(
        "SELECT jsonb_object_keys(to_jsonb(a)) FROM properties.authorizations a",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    columns.sort_unstable();
    let kept_out = NOT_GIVEN.map(|(column, _)| column);
    let mut decided = [&GIVEN[..], &kept_out].concat();
    decided.sort_unstable();
    assert_eq!(columns, decided, "decide whether the export has it");

    let given = export_given(conn, account, ana).await.unwrap();
    let given = format!("{:?}", given[0]);
    let has = |column: &str| {
        let field = if column == "property_id" {
            "property_code"
        } else {
            column
        };
        given.contains(&format!(" {field}: "))
    };
    for column in GIVEN {
        assert!(has(column), "{column}");
    }
    for (column, reason) in NOT_GIVEN {
        assert!(!has(column), "{column}: {reason}");
    }
    assert!(!given.contains(&bia.to_string()));
    let elsewhere = export_given(conn, Uuid::now_v7(), ana).await.unwrap();
    assert!(elsewhere.is_empty());
}
