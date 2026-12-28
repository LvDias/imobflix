use std::sync::Arc;

use shared_kernel::AuditAction;
use time::Duration;
use time::macros::{date, datetime};

use super::super::departure::hold_for_departure;
use super::super::erasure::erase_contact;
use super::super::record_access::{RecordIds, RecordLock, lock_records};
use super::*;
use crate::application::audit::{contact_anonymized, contact_merged, contact_revealed, deal_event};
use crate::application::repositories::traits::Erased;
use crate::application::repositories::traits::{
    ActivityRepository, ChecklistRepository, ContactDocumentRepository, LeadRepository,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityData, ActivityTarget, ChecklistItem, Closing, ContactData,
    ContactDocumentData, Deal, DealData, DealEnding, DealParty,
};
use crate::enterprise::value_objects::{DocumentKind, FileType, PartyRole, RecordKind, WhatsApp};
use crate::infra::database::deals::DealUpdate;
use crate::infra::database::{
    PostgresActivityRepository, PostgresChecklistRepository, PostgresContactDocumentRepository,
    PostgresLeadRepository,
};
use crate::test_support::{
    actor, broker, encryption, full_contact_data, holds_by_id, insert_contact, insert_deal, member,
    no_properties, wait_until_blocked,
};

const NOW: OffsetDateTime = datetime!(2026-12-23 15:00 UTC);
const SECRETS: [&str; 8] = [
    "segredo",
    "987650001",
    "52998224725",
    "1985-03-12",
    "74000000",
    "widowed",
    "7777777",
    "8888888",
];

const TREATED: &[(&str, &str)] = &[
    (
        "activities",
        "action_id action_user_id amount_cents author_id body contact_id created_at deal_id deleted_at details id kind occurred_at updated_at version workspace_id",
    ),
    (
        "arrivals",
        "arrived_at changes contact_id documents_erased_on files_may_name_others missing_files package_id repeated_document_of reviewed_at told_at workspace_id",
    ),
    // By the term, the short name stays only while a request to erase is still open.
    (
        "broker_requests",
        "answer answered_at answered_by_member_id answered_by_user_id contact_id created_at customer_name departure_id id kind note refuse_reason told_on waits_for_copy workspace_id",
    ),
    (
        "closing_owners",
        "closing_id contact_id deal_id recorded_at workspace_id",
    ),
    ("confirmed_erasures", "contact_id item_id kind workspace_id"),
    (
        "contact_data_facts",
        "block contact_id kept_value member_id recorded_at replaced_at workspace_id",
    ),
    (
        "contact_documents",
        "contact_id content_type created_at deal_id deleted_at file_name id kind sender_member_id size_bytes storage_key updated_at workspace_id",
    ),
    ("contact_labels", "contact_id label_id workspace_id"),
    (
        "contacts",
        "anonymized_at assignee_member_id birth_date city complement contact_type created_at deleted_at district document document_type email external_reference first_contact_on id legal_basis marital_status merged_into_id name name_key notes owner_member_id ownership ownership_reviewed_as_repeated ownership_reviewed_at profession profiles rg rg_issuer source state street street_number transferred_at updated_at version whatsapp workspace_id zip_code",
    ),
    // Texts of the account, linked to no customer.
    (
        "contract_templates",
        "action_id created_at deleted_at id kind name text updated_at version workspace_id",
    ),
    ("deal_assignees", "deal_id position user_id workspace_id"),
    (
        "deal_checklist_items",
        "created_at deal_id deleted_at done id position text updated_at version workspace_id",
    ),
    ("deal_labels", "deal_id label_id workspace_id"),
    (
        "deal_parties",
        "contact_id deal_id position role workspace_id",
    ),
    (
        "deals",
        "action_content_hash action_hash action_user_id closed_on closing_id contract_url created_at deleted_at description development development_id due_on external_reference fee_cents fee_percentage floor_plan floor_plan_id id loss_reason lost_on position possible_duplicate property_id property_title property_type property_use simple_stage_since stage_id transferred_at unit_id updated_at value_cents version workspace_id",
    ),
    (
        "departure_commissions",
        "amount_cents answer answered_at deal_id departure_id id percentage recorded_at recorded_by_member_id workspace_id",
    ),
    (
        "departure_contacts",
        "contact_id departure_id document_hash items_told_on left_at original_erased_at workspace_id",
    ),
    (
        "departure_contests",
        "amount_cents answer answered_at answered_by_member_id contested_at deal_id departure_id percentage reason workspace_id",
    ),
    (
        "departure_deals",
        "deal_id departure_id ended_as ended_at follows_the_broker held_by_documentation held_by_proposal held_until status was_seen workspace_id",
    ),
    (
        "departure_fields",
        "block changed_on contact_id departure_id value workspace_id",
    ),
    (
        "departure_files",
        "contact_id departure_id document_id workspace_id",
    ),
    (
        "departure_follow_ups",
        "departure_id follow_up_id workspace_id",
    ),
    (
        "departure_losses",
        "contact_id decided_at decided_by departure_id document_id ended_at files id reason workspace_id",
    ),
    (
        "departure_package_deals",
        "arrived_as content deal_id departure_id workspace_id",
    ),
    (
        "departure_package_fields",
        "block changed_on package_id value workspace_id",
    ),
    (
        "departure_package_files",
        "details document_id id package_id sha256 storage_key workspace_id",
    ),
    (
        "departure_packages",
        "arrived_at checked_at contact_id content departure_id documents_erased_on erased_at erased_blocks id refused_since told_days warned_on workspace_id",
    ),
    (
        "departure_referrals",
        "contact_id content departure_id referrer_id workspace_id",
    ),
    (
        "departure_requests",
        "answer answer_at_most answer_until answered_at block contact_id contest_reason contested_before copy_erased_at created_at customer_name departure_id document_id erasure_request_id id kind next_tell_at note recorded_by_member_id recorded_by_user_id tell_attempts told_at waits_for_hold workspace_id",
    ),
    (
        "departure_settlements",
        "contestable_as contestable_on deal_id departure_id property_title takes_commission was_seen workspace_id",
    ),
    (
        "departure_wait_emails",
        "attempts day id next_attempt_at provider_worked sent_at user_id",
    ),
    (
        "departures",
        "ended_by_member_id hold_days id left_at member_id next_tell_at tell_attempts told_at user_id workspace_id",
    ),
    ("erased_accounts", "workspace_id"),
    (
        "erasure_closings",
        "closed_by_member_id closing_id confirmed_at confirmed_by_member_id deal_id recorded_at request_id workspace_id",
    ),
    (
        "erasure_request_emails",
        "attempts contact_id day id member_id next_attempt_at sent_at workspace_id",
    ),
    (
        "erasure_requests",
        "agreed_at attach_until attached_at attached_by_member_id attachment_key attachment_sha256 block broker_member_id cancelled_by_member_id closed_at closing_refused_at closing_refused_by_member_id contact_id contest_reason contest_until contested_at contested_by_member_id created_at departed_at document_id id items_since items_told_on question_since question_told_on reason requested_by_member_id requested_by_user_id retained_until status target term_told_at workspace_id",
    ),
    (
        "follow_ups",
        "action action_id action_user_id assignee_id completed_at contact_id created_at deal_id deleted_at due_on due_time id is_visit note property_id result_id updated_at workspace_id",
    ),
    (
        "hold_facts",
        "activity_id deal_id ended_at ended_by_member_id id member_id reason recorded_at workspace_id",
    ),
    (
        "labels",
        "color created_at deleted_at id name name_key updated_at workspace_id",
    ),
    (
        "lead_form_consents",
        "created_at form_id notice policy_name policy_url text version workspace_id",
    ),
    (
        "lead_forms",
        "consent_version created_at id intent is_active is_broker_site name public_key sites updated_at version workspace_id",
    ),
    (
        "lead_submissions",
        "accepted_at consent_version form_id lead_id page_url submission_id workspace_id",
    ),
    (
        "leads",
        "campaign contact_id created_at deal_id deleted_at desired_installment_cents down_payment_cents external_reference id intent message property_of_interest received_at source updated_at utm_campaign utm_content utm_medium utm_source utm_term version workspace_id",
    ),
    (
        "owner_notice_emails",
        "attempts day id member_id next_attempt_at sent_at workspace_id",
    ),
    (
        "owner_notices",
        "actor_member_id contact_id deal_id emailed_on fields id kind member_id occurred_at previous_value property_id removed_user_ids seen_at workspace_id",
    ),
    (
        "ownership_requests",
        "answered_at answered_by_member_id contact_id created_at from_member_id id reason requested_by_member_id side status to_member_id workspace_id",
    ),
    (
        "property_searches",
        "bedrooms_from categories city city_key contact_id district_keys districts has_other_author is_filled price_from_cents price_to_cents purpose recorded_by_user_id state updated_at version workspace_id",
    ),
    (
        "referrals",
        "contact_id has_other_author invalid_reason invalidated_at note recorded_at recorded_by_user_id referrer_id version workspace_id",
    ),
    (
        "site_lead_notices",
        "last_sent_at waiting_since workspace_id",
    ),
    (
        "stages",
        "created_at deleted_at funnel id kind name name_key position simple_stage updated_at workspace_id",
    ),
];

#[sqlx::test(migrations = "./migrations")]
async fn every_column_was_looked_at_by_the_erasure_the_export_and_the_merge(pool: PgPool) {
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, string_agg(column_name, ' ' ORDER BY column_name COLLATE \"C\") \
         FROM information_schema.columns \
         WHERE table_schema = 'customers' AND table_name <> '_sqlx_migrations' GROUP BY table_name \
         ORDER BY table_name COLLATE \"C\"",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let treated: Vec<(String, String)> = TREATED
        .iter()
        .map(|(table, columns)| (table.to_string(), columns.to_string()))
        .collect();

    assert_eq!(
        columns, treated,
        "a new table or column of customers: treat it in PostgresPrivacyRepository, \
         in docs/conventions/customers-privacy.md and here"
    );
}

async fn repository(pool: &PgPool) -> PostgresPrivacyRepository {
    shared_kernel::migrate(pool).await.unwrap();
    PostgresPrivacyRepository::new(
        pool.clone(),
        encryption(),
        crate::test_support::no_properties(),
    )
}

fn secret_data(name: &str) -> ContactData {
    let text = |value: &str| Some(format!("Segredo {value}"));
    let mut data = full_contact_data();
    data.name = name.into();
    data.whatsapp = WhatsApp::parse("62987650001").unwrap();
    data.email =
        Some(crate::enterprise::value_objects::Email::parse("segredo@example.com").unwrap());
    data.marital_status = Some(crate::enterprise::value_objects::MaritalStatus::Widowed);
    data.rg_issuer = text("SSP");
    data.profession = text("profissão");
    data.address.street = text("rua");
    data.address.complement = text("casa");
    data.address.district = text("bairro");
    data.address.city = text("cidade");
    data.notes = text("nota");
    data.external_reference = text("planilha");
    data
}

async fn insert(pool: &PgPool, workspace_id: Uuid, data: ContactData) -> Contact {
    let contact = Contact::new(workspace_id, data, NOW).unwrap();
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &contact, None)
        .await
        .unwrap();
    contact
}

async fn run(pool: &PgPool, sql: &'static str, ids: [Uuid; 3]) {
    let mut query = sqlx::query(sql);
    for id in ids {
        query = query.bind(id);
    }
    query.execute(pool).await.unwrap();
}

async fn fill(pool: &PgPool, contact: &Contact, deal: &Deal) {
    let ids = [contact.workspace_id(), contact.id(), deal.id()];
    for sql in [
        "UPDATE customers.deals SET description = 'Segredo descrição', external_reference = 'Segredo ref', \
         contract_url = 'https://segredo.example/contrato', property_title = 'Casa Azul', value_cents = 100 \
         WHERE workspace_id = $1 AND id = $3 AND $2::uuid IS NOT NULL",
        "INSERT INTO customers.deal_checklist_items (id, workspace_id, deal_id, text, done, position, created_at, updated_at, deleted_at) \
         SELECT gen_random_uuid(), $1, $3, 'Segredo item', false, n, now(), now(), CASE n WHEN 2 THEN now() END \
         FROM generate_series(1, 2) n WHERE $2::uuid IS NOT NULL",
        "INSERT INTO customers.activities (id, workspace_id, contact_id, deal_id, kind, body, details, occurred_at, created_at, updated_at, deleted_at) \
         SELECT gen_random_uuid(), $1, contact_id::uuid, deal_id::uuid, kind, 'Segredo ' || kind, details::jsonb, now(), now(), now(), deleted_at \
         FROM (VALUES ($2, NULL, 'note', NULL, NULL), ($2, NULL, 'call', NULL, now()), (NULL, $3, 'note', NULL, NULL), \
         (NULL, $3, 'deal_reopened', NULL, NULL), ($2, $3, 'site_form', '{\"form\": {\"form_name\": \"Contato\"}}', NULL)) \
         AS a (contact_id, deal_id, kind, details, deleted_at)",
        "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, deal_id, assignee_id, action, due_on, is_visit, note, completed_at, deleted_at, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, $2, $3, $1, 'Segredo ação', '2026-12-30', true, 'Segredo da visita', completed_at, deleted_at, now(), now() \
         FROM (VALUES (NULL::timestamptz, NULL::timestamptz), (now(), NULL), (NULL, now())) AS f (completed_at, deleted_at)",
        "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, deal_id, kind, file_name, storage_key, content_type, size_bytes, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, contact_id::uuid, deal_id::uuid, 'other', 'segredo.pdf', gen_random_uuid()::text, 'application/pdf', 1, now(), now() \
         FROM (VALUES ($2, NULL), (NULL, $3)) AS f (contact_id, deal_id)",
        "INSERT INTO customers.leads (id, workspace_id, contact_id, deal_id, intent, source, campaign, utm_source, utm_medium, utm_campaign, \
         utm_term, utm_content, property_of_interest, down_payment_cents, desired_installment_cents, message, external_reference, received_at, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, $3, 'buy', 'site', 'segredo', 'segredo', 'segredo', 'segredo', 'segredo', 'segredo', 'segredo', \
         7777777, 8888888, 'segredo', 'segredo', now(), now(), now())",
        "INSERT INTO customers.lead_forms (id, workspace_id, public_key, name, intent, sites, is_active, consent_version, version, created_at, updated_at) \
         SELECT $3, $1, $3, 'Contato', 'buy', '{https://www.exemplo.com.br}', true, 1, 1, now(), now() WHERE $2::uuid IS NOT NULL",
        "INSERT INTO customers.lead_form_consents (workspace_id, form_id, version, text, created_at) \
         SELECT $1, $3, 1, 'Autorizo o contato.', now() WHERE $2::uuid IS NOT NULL",
        "INSERT INTO customers.lead_submissions (lead_id, workspace_id, form_id, submission_id, consent_version, page_url, accepted_at) \
         SELECT id, $1, $3, gen_random_uuid(), 1, 'https://www.exemplo.com.br/segredo', now() FROM customers.leads \
         WHERE workspace_id = $1 AND contact_id = $2 AND deal_id = $3",
        "INSERT INTO customers.labels (id, workspace_id, name, color, created_at, updated_at) \
         SELECT $3, $1, right($3::text, 12), 'red', now(), now() WHERE $2::uuid IS NOT NULL",
        "INSERT INTO customers.contact_labels (workspace_id, contact_id, label_id) VALUES ($1, $2, $3)",
    ] {
        run(pool, sql, ids).await;
    }
}

async fn dump(pool: &PgPool, workspace_id: Uuid) -> String {
    let mut all = String::new();
    for (table, columns) in TREATED {
        let filter = if columns.split(' ').any(|column| column == "workspace_id") {
            "workspace_id = $1"
        } else {
            "$1::uuid IS NOT NULL"
        };
        let rows: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT string_agg(t::text, ' ') FROM customers.{table} t WHERE {filter}"
        )))
        .bind(workspace_id)
        .fetch_one(pool)
        .await
        .unwrap();
        all += &format!("{table}: {}\n", rows.unwrap_or_default().to_lowercase());
    }
    all
}

async fn count(pool: &PgPool, sql: &'static str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn current(pool: &PgPool, contact: &Contact) -> Contact {
    let mut conn = pool.acquire().await.unwrap();
    contacts::find(
        &mut conn,
        &encryption(),
        Scope::everything_in(contact.workspace_id()),
        contact.id(),
    )
    .await
    .unwrap()
    .unwrap()
}

async fn deal(pool: &PgPool, deal: &Deal) -> Deal {
    let mut conn = pool.acquire().await.unwrap();
    deals::find(
        &mut conn,
        Scope::everything_in(deal.workspace_id()),
        deal.id(),
    )
    .await
    .unwrap()
    .unwrap()
}

async fn change_deal(pool: &PgPool, before: &Deal, data: DealData) -> Result<(), UseCaseError> {
    let after = before.updated(data).unwrap();
    let mut tx = pool.begin().await.unwrap();
    let change = DealUpdate {
        scope: Scope::everything_in(before.workspace_id()),
        before,
        after: &after,
        outcome: None,
    };
    deals::update(&mut tx, change, None, clock::now()).await?;
    tx.commit().await.unwrap();
    Ok(())
}

async fn merge(
    repository: &PostgresPrivacyRepository,
    before: &Contact,
    removed: &Contact,
) -> Result<MergeResult, UseCaseError> {
    let author = actor(before.workspace_id(), &[]);
    merge_as(&author, repository, before, removed).await
}

async fn merge_as(
    author: &shared_kernel::Actor,
    repository: &PostgresPrivacyRepository,
    before: &Contact,
    removed: &Contact,
) -> Result<MergeResult, UseCaseError> {
    let after = before.merged_with(removed)?;
    repository
        .merge(ContactMerge {
            scope: Scope::everything_in(before.workspace_id()),
            before,
            after: &after,
            removed,
            author_id: author.user_id(),
            audit: &|member| contact_merged(author, before, &after, removed, member),
            deal_audit: &|before, after| {
                deal_event(author, AuditAction::Updated, Some(before), after)
            },
        })
        .await
}

async fn anonymize(
    repository: &PostgresPrivacyRepository,
    contact: &Contact,
    now: OffsetDateTime,
) -> Result<AnonymizeResult, UseCaseError> {
    let (workspace_id, id) = (contact.workspace_id(), contact.id());
    let author = actor(workspace_id, &[]);
    let audit = |erased: &Erased| contact_anonymized(&author, id, erased);
    let name = &contact.data().name;
    repository
        .anonymize(
            Scope::everything_in(workspace_id),
            id,
            name,
            &ShownToErase::default(),
            now,
            &audit,
        )
        .await
}

fn party(contact: &Contact, role: PartyRole) -> DealParty {
    DealParty {
        contact_id: contact.id(),
        role,
    }
}

async fn closed(pool: &PgPool, deal: &Deal, closed_on: Date) {
    sqlx::query("UPDATE customers.deals SET closing_id = id, closed_on = $2 WHERE id = $1")
        .bind(deal.id())
        .bind(closed_on)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn a_merge_moves_everything_and_a_closing_keeps_its_data(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let kept = insert_contact(&pool, workspace_id, "Ana I.").await;
    let removed = insert(&pool, workspace_id, secret_data("Ana Inventada")).await;
    let shared = insert_deal(&pool, &[&removed, &kept]).await;
    let roles = vec![
        party(&removed, PartyRole::Buyer),
        party(&kept, PartyRole::CoBuyer),
    ];
    let data = DealData {
        parties: roles,
        ..shared.data().clone()
    };
    change_deal(&pool, &shared, data).await.unwrap();
    let shared = deal(&pool, &shared).await;
    fill(&pool, &removed, &shared).await;
    let sold = insert_deal(&pool, &[&removed]).await;
    closed(&pool, &sold, date!(2026 - 12 - 22)).await;
    let gone = insert_deal(&pool, &[&removed]).await;
    let mut conn = pool.acquire().await.unwrap();
    deals::remove(
        &mut conn,
        Scope::everything_in(gone.workspace_id()),
        &gone,
        NOW,
    )
    .await
    .unwrap();
    drop(conn);
    let before = deal(&pool, &sold).await;

    let result = merge(&repository, &kept, &removed).await.unwrap();

    assert!(result == MergeResult::Merged);
    let saved = current(&pool, &kept).await;
    assert_eq!((saved.data().name.as_str(), saved.version()), ("Ana I.", 2));
    assert!(saved.data().document == removed.data().document);
    assert!(saved.data().rg == removed.data().rg);
    let one = [party(&kept, PartyRole::Buyer)];
    let after = deal(&pool, &sold).await;
    assert_eq!(after.data().parties, one);
    assert_eq!(after.closing(), before.closing());
    assert_eq!(deal(&pool, &shared).await.data().parties, one);
    for (table, expected) in [
        ("deal_parties", 3),
        ("contact_labels", 1),
        ("leads", 1),
        ("follow_ups", 3),
        ("contact_documents", 1),
    ] {
        let sql = format!(
            "SELECT count(*) FILTER (WHERE contact_id = $1), count(*) FILTER (WHERE contact_id = $2) \
             FROM customers.{table}"
        );
        let counted: (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(kept.id())
            .bind(removed.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(counted, (expected, 0), "{table}");
    }
    let left = "SELECT count(*) FROM customers.activities WHERE contact_id = $1";
    assert_eq!(count(&pool, left, removed.id()).await, 0);
    let role_changes = "SELECT count(*) FROM customers.activities \
        WHERE contact_id = $1 AND kind = 'party_role_changed' AND details->'change'->>'to' = 'buyer'";
    assert_eq!(count(&pool, role_changes, kept.id()).await, 1);
    let mut conn = pool.acquire().await.unwrap();
    let old = contacts::find(
        &mut conn,
        &encryption(),
        Scope::everything_in(workspace_id),
        removed.id(),
    )
    .await;
    assert!(old.unwrap().is_none());
    let old = contacts::find_anonymized(
        &mut conn,
        &encryption(),
        Scope::everything_in(workspace_id),
        removed.id(),
    )
    .await;
    assert!(old.unwrap().is_none());
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(events, 4);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refused_merge_changes_nothing(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let kept = insert_contact(&pool, workspace_id, "Ana I.").await;
    let removed = insert(&pool, workspace_id, secret_data("Ana Inventada")).await;
    insert_deal(&pool, &[&removed]).await;
    let both = insert_deal(&pool, &[&removed, &kept]).await;
    let data = DealData {
        parties: vec![
            party(&removed, PartyRole::Buyer),
            party(&kept, PartyRole::Seller),
        ],
        ..both.data().clone()
    };
    change_deal(&pool, &both, data).await.unwrap();
    let other_workspace = insert_contact(&pool, Uuid::now_v7(), "Bia").await;
    let stale = removed.updated(removed.data().clone(), NOW).unwrap();
    let before = dump(&pool, workspace_id).await;

    let refused = merge(&repository, &kept, &removed).await.unwrap();
    assert!(matches!(refused, MergeResult::OppositeSides { deal_id, .. } if deal_id == both.id()));
    for other in [&other_workspace, &stale] {
        let error = merge(&repository, &kept, other).await.err().unwrap();
        assert_eq!(error.status(), 409);
    }

    assert_eq!(dump(&pool, workspace_id).await, before);
    current(&pool, &other_workspace).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn anonymizing_leaves_no_personal_value_in_any_table_nor_in_a_chain_of_merges(pool: PgPool) {
    let repository = repository(&pool).await;
    let [workspace_id, elsewhere] = [Uuid::now_v7(), Uuid::now_v7()];
    let first = insert(&pool, workspace_id, secret_data("Segredo A")).await;
    let plain = |name: &str| ContactData {
        document: None,
        ..secret_data(name)
    };
    let second = insert(&pool, workspace_id, plain("Segredo B")).await;
    let last = insert(&pool, workspace_id, plain("Segredo Ç")).await;
    let stranger = insert(&pool, elsewhere, secret_data("Segredo Alheio")).await;
    for contact in [&first, &second, &last, &stranger] {
        let deal = insert_deal(&pool, &[contact]).await;
        fill(&pool, contact, &deal).await;
    }
    let gone = insert_deal(&pool, &[&last]).await;
    fill(&pool, &last, &gone).await;
    let mut conn = pool.acquire().await.unwrap();
    deals::remove(
        &mut conn,
        Scope::everything_in(gone.workspace_id()),
        &gone,
        NOW,
    )
    .await
    .unwrap();
    drop(conn);
    let untouched = dump(&pool, elsewhere).await;
    merge(&repository, &second, &first).await.unwrap();
    let second = current(&pool, &second).await;
    merge(&repository, &last, &second).await.unwrap();
    let merged = dump(&pool, workspace_id).await;
    for secret in SECRETS {
        assert!(merged.contains(secret), "{secret}");
    }

    let author = actor(workspace_id, &[]);
    let audit = |erased: &Erased| contact_anonymized(&author, last.id(), erased);
    let typed = " segredo   c ";
    let result = repository
        .anonymize(
            Scope::everything_in(workspace_id),
            last.id(),
            typed,
            &ShownToErase::default(),
            NOW,
            &audit,
        )
        .await
        .unwrap();

    let AnonymizeResult::Anonymized(erased) = result else {
        panic!("refused");
    };
    assert_eq!(erased.deal_ids.len(), 4);
    assert_eq!(erased.storage_keys.len(), 8);
    let left = dump(&pool, workspace_id).await;
    for secret in SECRETS {
        assert!(!left.contains(secret), "{secret}: {left}");
    }
    let empty: i64 = count(
        &pool,
        "SELECT count(*) FROM customers.contacts WHERE workspace_id = $1 AND rg IS NULL AND document IS NULL \
         AND street_number IS NULL AND state IS NULL AND profiles = '{}' \
         AND name = 'Pessoa removida' AND whatsapp = '' AND anonymized_at IS NOT NULL AND legal_basis = 'pre_contract'",
        workspace_id,
    )
    .await;
    assert_eq!(empty, 3);
    for (sql, expected) in [
        (
            "SELECT count(*) FROM customers.contact_labels WHERE workspace_id = $1",
            0,
        ),
        (
            "SELECT count(*) FROM customers.lead_submissions WHERE workspace_id = $1 AND consent_version = 1",
            4,
        ),
        (
            "SELECT count(*) FROM customers.follow_ups WHERE workspace_id = $1 AND deleted_at IS NULL",
            4,
        ),
        (
            "SELECT count(*) FROM customers.deals WHERE workspace_id = $1 AND property_title = 'Casa Azul' AND value_cents = 100",
            4,
        ),
        (
            "SELECT count(*) FROM customers.contact_documents WHERE workspace_id = $1 AND deleted_at IS NULL",
            0,
        ),
        (
            "SELECT count(*) FROM customers.deal_checklist_items WHERE workspace_id = $1 AND deleted_at IS NULL",
            0,
        ),
    ] {
        assert_eq!(count(&pool, sql, workspace_id).await, expected, "{sql}");
    }
    assert_eq!(dump(&pool, elsewhere).await, untouched);
    let events: String =
        sqlx::query_scalar("SELECT string_agg(payload::text, ' ') FROM kernel.outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
    for secret in SECRETS {
        assert!(!events.to_lowercase().contains(secret), "{secret}");
    }

    let mut conn = pool.acquire().await.unwrap();
    for (workspace, contact, expected) in [
        (workspace_id, &last, true),
        (workspace_id, &first, false),
        (elsewhere, &last, false),
    ] {
        let found = contacts::find_anonymized(
            &mut conn,
            &encryption(),
            Scope::everything_in(workspace),
            contact.id(),
        )
        .await;
        assert_eq!(found.unwrap().is_some(), expected);
    }
    drop(conn);
    let again = anonymize(&repository, &last, NOW).await;
    assert!(matches!(again, Err(UseCaseError::NotFound("contact"))));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_shared_deal_is_erased_only_with_the_last_person_in_it(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let ana = insert(&pool, workspace_id, secret_data("Segredo Ana")).await;
    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let shared = insert_deal(&pool, &[&ana, &bia]).await;
    fill(&pool, &ana, &shared).await;
    let shared = deal(&pool, &shared).await;

    let AnonymizeResult::Anonymized(erased) = anonymize(&repository, &ana, NOW).await.unwrap()
    else {
        panic!("refused");
    };
    assert_eq!((erased.deal_ids.len(), erased.storage_keys.len()), (0, 1));
    let kept = deal(&pool, &shared).await;
    assert!(kept == shared);
    let texts = "SELECT count(*) FROM customers.activities WHERE deal_id = $1 AND body IS NOT NULL";
    assert_eq!(count(&pool, texts, shared.id()).await, 2);

    let caio = insert_contact(&pool, workspace_id, "Caio Inventado").await;
    let with_caio = DealData {
        parties: [
            shared.data().parties.clone(),
            vec![party(&caio, PartyRole::CoBuyer)],
        ]
        .concat(),
        ..shared.data().clone()
    };
    change_deal(&pool, &shared, with_caio).await.unwrap();
    let current = deal(&pool, &shared).await;
    let without_both = DealData {
        parties: vec![party(&bia, PartyRole::Buyer)],
        ..current.data().clone()
    };
    change_deal(&pool, &current, without_both).await.unwrap();
    let current = deal(&pool, &shared).await;
    let back = DealData {
        parties: shared.data().parties.clone(),
        ..current.data().clone()
    };
    let refused = change_deal(&pool, &current, back).await;
    assert!(matches!(refused, Err(UseCaseError::NotFound("contact"))));

    let AnonymizeResult::Anonymized(erased) = anonymize(&repository, &bia, NOW).await.unwrap()
    else {
        panic!("refused");
    };
    assert_eq!(erased.deal_ids, [shared.id()]);
    assert_eq!(deal(&pool, &shared).await.data().description, None);
    assert_eq!(count(&pool, texts, shared.id()).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_people_of_one_deal_erased_at_once_leave_nothing_of_the_deal(pool: PgPool) {
    let repository = Arc::new(repository(&pool).await);
    for _ in 0..5 {
        let workspace_id = Uuid::now_v7();
        let ana = insert(&pool, workspace_id, secret_data("Segredo Ana")).await;
        let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
        let shared = insert_deal(&pool, &[&ana, &bia]).await;
        fill(&pool, &ana, &shared).await;

        let (one, two) = tokio::join!(
            anonymize(&repository, &ana, NOW),
            anonymize(&repository, &bia, NOW)
        );

        one.unwrap();
        two.unwrap();
        let left = dump(&pool, workspace_id).await;
        assert!(!left.contains("segredo"), "{left}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_closing_holds_the_data_for_five_years_also_through_a_merge(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let kept = insert_contact(&pool, workspace_id, "Ana I.").await;
    let removed = insert(&pool, workspace_id, secret_data("Ana Inventada")).await;
    let closed_on = date!(2026 - 12 - 22);
    let old = insert_deal(&pool, &[&removed]).await;
    closed(&pool, &old, date!(2020 - 01 - 10)).await;
    let sold = insert_deal(&pool, &[&removed]).await;
    closed(&pool, &sold, closed_on).await;
    merge(&repository, &kept, &removed).await.unwrap();
    let kept = current(&pool, &kept).await;
    let before = dump(&pool, workspace_id).await;

    let last_day = datetime!(2031-12-22 02:59 UTC);
    for now in [NOW, last_day] {
        let refused = anonymize(&repository, &kept, now).await.unwrap();
        assert_eq!(
            refused,
            AnonymizeResult::Retained {
                closed_on,
                as_owner: false,
                of_rental: false,
            }
        );
    }
    assert_eq!(dump(&pool, workspace_id).await, before);

    let allowed = last_day + Duration::MINUTE;
    let author = actor(workspace_id, &[]);
    let audit = |erased: &Erased| contact_anonymized(&author, kept.id(), erased);
    let other = repository
        .anonymize(
            Scope::everything_in(workspace_id),
            kept.id(),
            "Bia",
            &ShownToErase::default(),
            allowed,
            &audit,
        )
        .await;
    assert_eq!(other.unwrap(), AnonymizeResult::OtherName);
    let done = anonymize(&repository, &kept, allowed).await.unwrap();
    assert!(matches!(done, AnonymizeResult::Anonymized(_)));
    let saved = deal(&pool, &sold).await;
    assert_eq!(
        saved.data().ending,
        Some(DealEnding::Closed(Closing {
            id: sold.id(),
            closed_on
        }))
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_save_that_started_before_the_erasure_brings_nothing_back(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let ana = insert(&pool, workspace_id, secret_data("Segredo Ana")).await;
    let own = insert_deal(&pool, &[&ana]).await;
    fill(&pool, &ana, &own).await;
    let own = deal(&pool, &own).await;
    let leads_repository = PostgresLeadRepository::new(pool.clone());
    let mut conn = pool.acquire().await.unwrap();
    let [lead] = leads::list_even_removed(&mut conn, Scope::everything_in(workspace_id), ana.id())
        .await
        .unwrap()
        .try_into()
        .unwrap_or_else(|_| panic!("one lead"));
    drop(conn);
    let activities = PostgresActivityRepository::new(pool.clone());
    let started = clock::now();
    let mut records = Vec::new();
    for target in [
        ActivityTarget::Contact(ana.id()),
        ActivityTarget::Deal(own.id()),
    ] {
        let record = |text: Option<&str>| ActivityData {
            author_id: None,
            occurred_at: started,
            content: ActivityContent::Record {
                target,
                kind: RecordKind::Call,
                text: text.map(Into::into),
                amount_cents: None,
                proposal: None,
            },
        };
        let saved =
            Activity::new(workspace_id, record(Some("Segredo dito")), clock::now()).unwrap();
        let audit = contact_revealed(&actor(workspace_id, &[]), ana.id(), "x").unwrap();
        activities
            .insert(
                Scope::everything_in(saved.workspace_id()),
                &saved,
                None,
                &audit,
            )
            .await
            .unwrap();
        let edited = saved
            .updated(record(Some("Segredo de novo")), clock::now())
            .unwrap();
        records.push((saved, edited, audit));
    }

    anonymize(&repository, &ana, NOW).await.unwrap();

    for (before, after, audit) in &records {
        let refused = activities
            .update(
                Scope::everything_in(before.workspace_id()),
                None,
                before,
                after,
                audit,
            )
            .await;
        assert_eq!(refused.unwrap_err().status(), 409);
    }
    let changed = lead.item.updated(lead.item.data().clone()).unwrap();
    let refused = leads_repository
        .update(
            Scope::everything_in(changed.workspace_id()),
            &lead.item,
            &changed,
            &records[0].2,
        )
        .await;
    assert_eq!(refused.unwrap_err().status(), 409);
    let found = leads_repository
        .find_by_id(Scope::everything_in(workspace_id), lead.item.id())
        .await;
    assert!(found.unwrap().is_none());
    let refused = change_deal(&pool, &own, own.data().clone()).await;
    assert_eq!(refused.unwrap_err().status(), 409);
    let edited = ana.updated(ana.data().clone(), clock::now()).unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let refused = contacts::update(
        &mut conn,
        &encryption(),
        Scope::everything_in(ana.workspace_id()),
        &ana,
        &edited,
    )
    .await;
    assert_eq!(refused.unwrap_err().status(), 409);
    drop(conn);
    let left = dump(&pool, workspace_id).await;
    assert!(!left.contains("segredo"), "{left}");
}

#[sqlx::test(migrations = "./migrations")]
async fn merging_erasing_and_editing_at_once_never_break_nor_leave_half(pool: PgPool) {
    let repository = Arc::new(repository(&pool).await);
    for round in 0..12 {
        let workspace_id = Uuid::now_v7();
        let kept = insert_contact(&pool, workspace_id, "Ana I.").await;
        let removed = insert(&pool, workspace_id, secret_data("Segredo Ana")).await;
        let own = insert_deal(&pool, &[&removed]).await;
        fill(&pool, &removed, &own).await;
        let edited = ContactData {
            notes: Some("Segredo editado".into()),
            ..removed.data().clone()
        };
        let edited = removed.updated(edited, clock::now()).unwrap();
        let edit = async {
            let mut conn = pool.acquire().await.unwrap();
            contacts::update(
                &mut conn,
                &encryption(),
                Scope::everything_in(removed.workspace_id()),
                &removed,
                &edited,
            )
            .await
        };

        let (merged, erased, edit) = if round % 2 == 0 {
            tokio::join!(
                merge(&repository, &kept, &removed),
                anonymize(&repository, &removed, NOW),
                edit
            )
        } else {
            let (edit, erased, merged) = tokio::join!(
                edit,
                anonymize(&repository, &removed, NOW),
                merge(&repository, &kept, &removed)
            );
            (merged, erased, edit)
        };

        for error in [
            merged.as_ref().err(),
            erased.as_ref().err(),
            edit.as_ref().err(),
        ]
        .into_iter()
        .flatten()
        {
            assert!([404, 409].contains(&error.status().as_u16()), "{error}");
        }
        assert!(merged.is_ok() != erased.is_ok());
        assert!(!(merged.is_ok() && edit.is_ok()));
        let left = dump(&pool, workspace_id).await;
        assert_eq!(left.contains("segredo"), merged.is_ok(), "{left}");
        let parties = &deal(&pool, &own).await.data().parties.clone();
        let expected = if merged.is_ok() { &kept } else { &removed };
        assert_eq!(*parties, [party(expected, PartyRole::Buyer)]);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn something_attached_during_a_merge_waits_and_is_refused(pool: PgPool) {
    let repository = Arc::new(repository(&pool).await);
    let workspace_id = Uuid::now_v7();
    let kept = insert_contact(&pool, workspace_id, "Ana I.").await;
    let removed = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let mut attaching = pool.begin().await.unwrap();
    contacts::hold(
        &mut attaching,
        Scope::everything_in(workspace_id),
        &[removed.id()],
    )
    .await
    .unwrap();
    let merging = tokio::spawn({
        let (repository, kept, removed) = (repository.clone(), kept.clone(), removed.clone());
        async move { merge(&repository, &kept, &removed).await.map(|_| ()) }
    });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!merging.is_finished());
    sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, contact_id, kind, body, occurred_at, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'note', 'Chegou junto', now(), now(), now())",
    )
    .bind(workspace_id)
    .bind(removed.id())
    .execute(&mut *attaching)
    .await
    .unwrap();
    attaching.commit().await.unwrap();
    merging.await.unwrap().unwrap();

    let moved = "SELECT count(*) FROM customers.activities WHERE contact_id = $1";
    assert_eq!(count(&pool, moved, kept.id()).await, 1);
    let mut conn = pool.acquire().await.unwrap();
    let late = contacts::hold(
        &mut conn,
        Scope::everything_in(workspace_id),
        &[removed.id()],
    )
    .await;
    assert!(matches!(late, Err(UseCaseError::NotFound("contact"))));
}

#[sqlx::test(migrations = "./migrations")]
async fn an_export_has_only_this_person_and_leaves_out_what_may_speak_of_others(pool: PgPool) {
    let repository = repository(&pool).await;
    let [workspace_id, elsewhere] = [Uuid::now_v7(), Uuid::now_v7()];
    let old = insert(&pool, workspace_id, secret_data("Ana Antiga")).await;
    let ana = insert_contact(&pool, workspace_id, "Ana I.").await;
    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let own = insert_deal(&pool, &[&old]).await;
    fill(&pool, &old, &own).await;
    let shared = insert_deal(&pool, &[&bia, &ana]).await;
    fill(&pool, &bia, &shared).await;
    let gone = insert_deal(&pool, &[&old]).await;
    fill(&pool, &old, &gone).await;
    sqlx::query("UPDATE customers.lead_submissions SET consent_version = NULL WHERE form_id = $1")
        .bind(own.id())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE customers.labels SET deleted_at = now() WHERE id = $1")
        .bind(gone.id())
        .execute(&pool)
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    deals::remove(
        &mut conn,
        Scope::everything_in(gone.workspace_id()),
        &gone,
        NOW,
    )
    .await
    .unwrap();
    drop(conn);
    merge(&repository, &ana, &old).await.unwrap();
    let audit = contact_revealed(&actor(workspace_id, &[]), ana.id(), "export").unwrap();

    let export = repository
        .export(Scope::everything_in(workspace_id), ana.id(), audit.clone())
        .await
        .unwrap();

    assert_eq!(export.contact.data().name, "Ana I.");
    let [merged] = export.merged_contacts.as_slice() else {
        panic!("one merged contact");
    };
    assert!(merged.data() == old.data());
    let deals: Vec<(Uuid, bool, usize, bool)> = export
        .deals
        .iter()
        .map(|exported| {
            let deal = &exported.item;
            let checklist = deal.checklist.len();
            (
                deal.deal.id(),
                deal.is_only_person,
                checklist,
                exported.is_removed,
            )
        })
        .collect();
    let expected = [
        (own.id(), true, 2, false),
        (shared.id(), false, 0, false),
        (gone.id(), true, 2, true),
    ];
    assert_eq!(deals, expected);
    let checklist = &export.deals[0].item.checklist;
    assert_eq!(checklist.iter().filter(|item| item.is_removed).count(), 1);
    let marks = |marks: Vec<bool>| {
        let removed = marks.iter().filter(|is_removed| **is_removed).count();
        (marks.len() - removed, removed)
    };
    fn removed<T>(items: &[Exported<T>]) -> Vec<bool> {
        items.iter().map(|item| item.is_removed).collect()
    }
    assert_eq!(marks(removed(&export.leads)), (1, 1));
    assert_eq!(marks(removed(&export.labels)), (1, 1));
    assert_eq!(marks(removed(&export.follow_ups)), (2, 4));
    assert_eq!(marks(removed(&export.documents)), (3, 1));
    let mut proofs: Vec<_> = export.consents.iter().map(|c| c.text.as_deref()).collect();
    proofs.sort_unstable();
    assert_eq!(proofs, [None, Some("Autorizo o contato.")]);
    let texts = export.activities.iter();
    let texts = texts.filter(|item| item.item.text.is_some());
    let texts = texts.map(|item| item.is_removed).collect();
    assert_eq!(marks(texts), (5, 5));
    for (workspace, id) in [(elsewhere, ana.id()), (workspace_id, old.id())] {
        let missing = repository
            .export(Scope::everything_in(workspace), id, audit.clone())
            .await;
        assert_eq!(missing.err().unwrap().status(), 404);
    }
    let revealed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kernel.outbox WHERE payload->>'action' = 'revealed'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(revealed, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_reopened_deal_still_holds_the_data_from_its_last_closing(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let ana = insert(&pool, workspace_id, secret_data("Ana Inventada")).await;
    let reopened = insert_deal(&pool, &[&ana]).await;
    for closed_at in [
        datetime!(2020-03-01 12:00 UTC),
        datetime!(2026-12-23 01:00 UTC),
    ] {
        sqlx::query(
            "INSERT INTO customers.activities (id, workspace_id, deal_id, kind, amount_cents, occurred_at, \
             created_at, updated_at) VALUES (gen_random_uuid(), $1, $2, 'deal_closed', 100, $3, now(), now())",
        )
        .bind(workspace_id)
        .bind(reopened.id())
        .bind(closed_at)
        .execute(&pool)
        .await
        .unwrap();
    }

    let closed_on = date!(2026 - 12 - 22);
    let refused = anonymize(&repository, &ana, NOW).await.unwrap();
    assert_eq!(
        refused,
        AnonymizeResult::Retained {
            closed_on,
            as_owner: false,
            of_rental: false,
        }
    );
    let allowed = datetime!(2031-12-22 03:00 UTC);
    let done = anonymize(&repository, &ana, allowed).await.unwrap();
    assert!(matches!(done, AnonymizeResult::Anonymized(_)));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_removed_deal_is_erased_even_with_another_person_and_the_preview_says_so(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let ana = insert(&pool, workspace_id, secret_data("Segredo Ana")).await;
    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let alone = insert_deal(&pool, &[&ana]).await;
    let shared = insert_deal(&pool, &[&ana, &bia]).await;
    let gone = insert_deal(&pool, &[&ana, &bia]).await;
    fill(&pool, &ana, &shared).await;
    fill(&pool, &ana, &gone).await;
    let mut conn = pool.acquire().await.unwrap();
    deals::remove(
        &mut conn,
        Scope::everything_in(gone.workspace_id()),
        &gone,
        NOW,
    )
    .await
    .unwrap();
    drop(conn);

    for has_left in [true, false] {
        let left =
            "UPDATE customers.deals SET transferred_at = CASE WHEN $2 THEN now() END WHERE id = $1";
        let left = sqlx::query(left).bind(shared.id()).bind(has_left);
        assert_eq!(left.execute(&pool).await.unwrap().rows_affected(), 1);
        let preview = repository
            .list_shared_deals(Scope::everything_in(workspace_id), ana.id())
            .await;
        let preview: Vec<(Uuid, bool, bool)> = preview
            .unwrap()
            .iter()
            .map(|deal| (deal.id, deal.is_removed, deal.has_left))
            .collect();
        // Not `alone`, which is of nobody else.
        let expected = [(gone.id(), true, false), (shared.id(), false, has_left)];
        assert_eq!(preview, expected);
    }
    let elsewhere = repository
        .list_shared_deals(Scope::everything_in(Uuid::now_v7()), ana.id())
        .await;
    assert_eq!(elsewhere.err().unwrap().status(), 404);

    let AnonymizeResult::Anonymized(erased) = anonymize(&repository, &ana, NOW).await.unwrap()
    else {
        panic!("refused");
    };
    assert_eq!(erased.deal_ids, [alone.id(), gone.id()]);
    assert_eq!(erased.storage_keys.len(), 3);
    let texts = "SELECT count(*) FROM customers.activities WHERE deal_id = $1 AND body IS NOT NULL";
    assert_eq!(count(&pool, texts, gone.id()).await, 0);
    assert_eq!(count(&pool, texts, shared.id()).await, 2);
    let described =
        "SELECT count(*) FROM customers.deals WHERE id = $1 AND description IS NOT NULL";
    assert_eq!(count(&pool, described, gone.id()).await, 0);
    assert_eq!(count(&pool, described, shared.id()).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_erased_file_leaves_the_list_of_every_customer_who_left(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let gone = insert_deal(&pool, &[&ana, &bia]).await;
    let ids = [workspace_id, ana.id(), gone.id()];
    for sql in [
        "INSERT INTO customers.contact_documents (id, workspace_id, deal_id, kind, file_name, storage_key, \
         content_type, size_bytes, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, $3, 'other', 'a.pdf', 'a', 'application/pdf', 1, now(), now() \
         WHERE $2::uuid IS NOT NULL",
        "UPDATE customers.deals SET deleted_at = now() WHERE workspace_id = $1 AND id = $3 AND $2::uuid IS NOT NULL",
        "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
         SELECT $3, $1, $2, $2, $2, now()",
        "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id) \
         SELECT $1, $3, contact_id FROM customers.deal_parties WHERE deal_id = $3 AND $2::uuid IS NOT NULL",
        "INSERT INTO customers.departure_files (workspace_id, departure_id, contact_id, document_id) \
         SELECT $1, $3, c.contact_id, f.id FROM customers.departure_contacts c, customers.contact_documents f \
         WHERE $2::uuid IS NOT NULL",
        "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, content, checked_at) \
         SELECT contact_id, $1, $3, contact_id, '\\x01', now() FROM customers.departure_contacts WHERE $2::uuid IS NOT NULL",
        "INSERT INTO customers.departure_package_files (id, workspace_id, package_id, document_id, details, storage_key, sha256) \
         SELECT p.id, $1, p.id, f.id, '\\x01', p.id::text, sha256('a') \
         FROM customers.departure_packages p, customers.contact_documents f WHERE $2::uuid <> $3::uuid",
        "INSERT INTO customers.departure_package_fields (workspace_id, package_id, block, value) \
         SELECT $1, id, 'name', '\\x01' FROM customers.departure_packages WHERE $2::uuid <> $3::uuid",
        "INSERT INTO customers.departure_package_deals (workspace_id, departure_id, deal_id, content) \
         SELECT $1, $3, $3, '\\x01' WHERE $2::uuid IS NOT NULL",
    ] {
        run(&pool, sql, ids).await;
    }
    let listed = "SELECT count(*) FROM customers.departure_files WHERE workspace_id = $1";
    assert_eq!(count(&pool, listed, workspace_id).await, 2);

    let AnonymizeResult::Anonymized(_) = anonymize(&repository, &ana, NOW).await.unwrap() else {
        panic!("refused");
    };
    assert_eq!(count(&pool, listed, workspace_id).await, 0);
    let customers = "SELECT count(*) FROM customers.departure_contacts WHERE workspace_id = $1";
    assert_eq!(count(&pool, customers, workspace_id).await, 2);
    let waiting: Vec<Uuid> = sqlx::query_scalar(
        "SELECT contact_id FROM customers.departure_packages WHERE content IS NOT NULL",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(waiting, [bia.id()]);
    let erased = "SELECT count(*) FROM customers.departure_packages WHERE contact_id = $1 AND content IS NULL \
         AND erased_at IS NOT NULL";
    assert_eq!(count(&pool, erased, ana.id()).await, 1);
    let files = "SELECT count(*) FROM customers.departure_package_files WHERE workspace_id = $1";
    assert_eq!(count(&pool, files, workspace_id).await, 0);
    let values = "SELECT count(*) FROM customers.departure_package_fields WHERE package_id = $1";
    assert_eq!(count(&pool, values, ana.id()).await, 0);
    assert_eq!(count(&pool, values, bia.id()).await, 1);
    let deals = "SELECT count(*) FROM customers.departure_package_deals WHERE deal_id = $1";
    assert_eq!(count(&pool, deals, gone.id()).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_merge_does_not_wait_for_another_person_of_the_same_deal(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let kept = insert_contact(&pool, workspace_id, "Ana I.").await;
    let removed = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let third = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let shared = insert_deal(&pool, &[&removed, &third, &kept]).await;
    let mut other = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(third.id())
        .execute(&mut *other)
        .await
        .unwrap();

    let merging = merge(&repository, &kept, &removed);
    let merged = tokio::time::timeout(std::time::Duration::from_secs(5), merging).await;
    assert!(merged.expect("waited for the third person").unwrap() == MergeResult::Merged);
    other.rollback().await.unwrap();
    let parties: Vec<Uuid> = deal(&pool, &shared)
        .await
        .data()
        .parties
        .iter()
        .map(|party| party.contact_id)
        .collect();
    assert_eq!(parties, [kept.id(), third.id()]);
}

#[sqlx::test(migrations = "./migrations")]
async fn closing_and_erasing_at_once_never_erase_a_closed_deal(pool: PgPool) {
    let repository = repository(&pool).await;
    for _ in 0..8 {
        let workspace_id = Uuid::now_v7();
        let ana = insert(&pool, workspace_id, secret_data("Segredo Ana")).await;
        let own = insert_deal(&pool, &[&ana]).await;
        fill(&pool, &ana, &own).await;
        let own = deal(&pool, &own).await;
        let closing = Closing {
            id: Uuid::now_v7(),
            closed_on: date!(2026 - 12 - 22),
        };
        let data = DealData {
            ending: Some(DealEnding::Closed(closing)),
            ..own.data().clone()
        };

        let (closed, erased) = tokio::join!(
            change_deal(&pool, &own, data),
            anonymize(&repository, &ana, NOW)
        );

        let is_erased = matches!(erased.unwrap(), AnonymizeResult::Anonymized(_));
        assert!(closed.is_ok() != is_erased);
        let left = dump(&pool, workspace_id).await;
        assert_eq!(left.contains("segredo"), !is_erased);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn two_merges_in_a_row_and_an_edit_of_the_deal_at_once_never_lose_a_party(pool: PgPool) {
    let repository = repository(&pool).await;
    for _ in 0..8 {
        let workspace_id = Uuid::now_v7();
        let first = insert_contact(&pool, workspace_id, "Ana A").await;
        let second = insert_contact(&pool, workspace_id, "Ana B").await;
        let last = insert_contact(&pool, workspace_id, "Ana C").await;
        let shared = insert_deal(&pool, &[&first, &second]).await;
        let shared = deal(&pool, &shared).await;
        let data = DealData {
            description: Some("Editado junto".into()),
            ..shared.data().clone()
        };

        let (one, two, edited) = tokio::join!(
            merge(&repository, &second, &first),
            merge(&repository, &last, &second),
            change_deal(&pool, &shared, data)
        );

        let failures = [
            one.as_ref().err(),
            two.as_ref().err(),
            edited.as_ref().err(),
        ];
        for error in failures.into_iter().flatten() {
            assert_eq!(error.status(), 409, "{error}");
        }
        assert!(one.is_ok() != two.is_ok());
        let parties = deal(&pool, &shared).await.data().parties.clone();
        let ids: Vec<Uuid> = parties.iter().map(|party| party.contact_id).collect();
        let expected = if one.is_ok() {
            vec![second.id()]
        } else {
            vec![first.id(), last.id()]
        };
        assert_eq!(ids, expected);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn nothing_enters_a_deal_after_everybody_in_it_was_erased(pool: PgPool) {
    repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let own = insert_deal(&pool, &[&ana]).await;
    let audit = contact_revealed(&actor(workspace_id, &[]), ana.id(), "x").unwrap();
    let document = || {
        let data = ContactDocumentData {
            contact_id: None,
            deal_id: Some(own.id()),
            kind: DocumentKind::Identity,
            file_name: "segredo.pdf".into(),
            file_type: FileType::Pdf,
            size_bytes: 1,
            created_at: NOW,
        };
        ContactDocument::new(workspace_id, data).unwrap()
    };
    let documents = Arc::new(PostgresContactDocumentRepository::new(pool.clone()));

    let mut erasing = pool.begin().await.unwrap();
    lock_deals(&mut erasing, workspace_id, ana.id())
        .await
        .unwrap();
    let uploading = tokio::spawn({
        let (documents, document, audit) = (documents.clone(), document(), audit.clone());
        async move {
            documents
                .register(
                    Scope::everything_in(document.workspace_id()),
                    &document,
                    audit,
                )
                .await
        }
    });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!uploading.is_finished());
    erase_contact(
        &mut erasing,
        workspace_id,
        ana.id(),
        Cause::Request {
            reach: Reach::Everything,
            knows_already: &[],
        },
        NOW,
    )
    .await
    .unwrap();
    erasing.commit().await.unwrap();

    let refused = |result: Result<(), UseCaseError>| {
        assert!(matches!(result, Err(UseCaseError::Refused(_))));
    };
    refused(uploading.await.unwrap());
    refused(
        documents
            .register(
                Scope::everything_in(document().workspace_id()),
                &document(),
                audit.clone(),
            )
            .await,
    );
    let item = ChecklistItem::new(workspace_id, own.id(), "Segredo".into(), false).unwrap();
    let checklists = PostgresChecklistRepository::new(pool.clone());
    refused(
        checklists
            .register(
                Scope::everything_in(item.workspace_id()),
                &item,
                None,
                audit.clone(),
            )
            .await,
    );
    let comment = ActivityData {
        author_id: None,
        occurred_at: clock::now(),
        content: ActivityContent::Record {
            target: ActivityTarget::Deal(own.id()),
            kind: RecordKind::Note,
            text: Some("Segredo".into()),
            amount_cents: None,
            proposal: None,
        },
    };
    let comment = Activity::new(workspace_id, comment, clock::now()).unwrap();
    let activities = PostgresActivityRepository::new(pool.clone());
    refused(
        activities
            .insert(
                Scope::everything_in(comment.workspace_id()),
                &comment,
                None,
                &audit,
            )
            .await
            .map(|_| ()),
    );
    assert!(!dump(&pool, workspace_id).await.contains("segredo"));

    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let current = deal(&pool, &own).await;
    let data = DealData {
        parties: vec![
            party(&ana, PartyRole::Buyer),
            party(&bia, PartyRole::CoBuyer),
        ],
        ..current.data().clone()
    };
    change_deal(&pool, &current, data).await.unwrap();
    activities
        .insert(
            Scope::everything_in(comment.workspace_id()),
            &comment,
            None,
            &audit,
        )
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn leaving_a_reopened_deal_does_not_free_the_data_but_leaving_before_the_closing_does(
    pool: PgPool,
) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let ana = insert(&pool, workspace_id, secret_data("Ana Inventada")).await;
    let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    let caio = insert_contact(&pool, workspace_id, "Caio Inventado").await;
    let shared = insert_deal(&pool, &[&ana, &bia, &caio]).await;
    let leave = async |person: &Contact| {
        let current = deal(&pool, &shared).await;
        let mut data = current.data().clone();
        data.parties.retain(|party| party.contact_id != person.id());
        change_deal(&pool, &current, data).await.unwrap();
    };
    leave(&caio).await;
    sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, deal_id, kind, amount_cents, occurred_at, \
         created_at, updated_at) VALUES (gen_random_uuid(), $1, $2, 'deal_closed', 100, $3, now(), now())",
    )
    .bind(workspace_id)
    .bind(shared.id())
    .bind(clock::now())
    .execute(&pool)
    .await
    .unwrap();
    leave(&ana).await;

    let refused = anonymize(&repository, &ana, clock::now()).await.unwrap();
    assert!(matches!(refused, AnonymizeResult::Retained { .. }));
    let done = anonymize(&repository, &caio, clock::now()).await.unwrap();
    assert!(matches!(done, AnonymizeResult::Anonymized(_)));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_merge_takes_the_arrival_and_what_points_to_the_removed_one(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let kept = insert_contact(&pool, workspace_id, "Ana I.").await;
    let removed = insert_contact(&pool, workspace_id, "Ana Inventada").await;
    let third = insert_contact(&pool, workspace_id, "Bia Inventada").await;
    for (arrived, same) in [(&removed, &kept), (&third, &removed)] {
        let arrival = "INSERT INTO customers.arrivals (workspace_id, contact_id, package_id, arrived_at, \
             repeated_document_of, changes, missing_files, files_may_name_others) \
             VALUES ($1, $2, gen_random_uuid(), now(), $3, '{}', '{}', false)";
        run(&pool, arrival, [workspace_id, arrived.id(), same.id()]).await;
    }

    merge(&repository, &kept, &removed).await.unwrap();

    let arrivals: Vec<(Uuid, Option<Uuid>)> =
        sqlx::query_as("SELECT contact_id, repeated_document_of FROM customers.arrivals")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(arrivals.len(), 2);
    assert!(arrivals.contains(&(kept.id(), None)), "{arrivals:?}");
    assert!(
        arrivals.contains(&(third.id(), Some(kept.id()))),
        "{arrivals:?}"
    );
}

/// Two records of the same person, the first one already merged into the second, which has the higher id.
async fn merged_pair(pool: &PgPool, workspace_id: Uuid) -> [Contact; 2] {
    let gone = insert_contact(pool, workspace_id, "Carla Exemplo").await;
    let kept = insert_contact(pool, workspace_id, "Carla Exemplo").await;
    let repository = repository(pool).await;
    merge(&repository, &kept, &gone).await.unwrap();
    [gone, current(pool, &kept).await]
}

#[sqlx::test(migrations = "./migrations")]
async fn anonymizing_and_merging_hold_the_merged_records_too_by_id(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let [gone, kept] = merged_pair(&pool, workspace_id).await;
    let last = insert_contact(&pool, workspace_id, "Carla Exemplo").await;
    let ids = [gone.id(), kept.id(), last.id()];
    let merged = holds_by_id(&pool, &ids, merge(&repository, &last, &kept)).await;
    assert!(matches!(merged.unwrap(), MergeResult::Merged));
    let last = current(&pool, &last).await;
    let erased = holds_by_id(&pool, &ids, anonymize(&repository, &last, NOW)).await;
    assert!(matches!(erased.unwrap(), AnonymizeResult::Anonymized(_)));
}

/// The departure holds every customer the leaver attends, by id, and a merged one keeps who attended it.
#[sqlx::test(migrations = "./migrations")]
async fn a_departure_and_an_anonymization_both_finish(pool: PgPool) {
    let repository = repository(&pool).await;
    let author = broker(Uuid::now_v7());
    let leaver = member("Davi Inventado", true);
    let [_, kept] = merged_pair(&pool, author.workspace_id()).await;
    let deal = insert_deal(&pool, &[&kept]).await;
    sqlx::query("UPDATE customers.contacts SET ownership = 'agency', assignee_member_id = $1")
        .bind(leaver.id)
        .execute(&pool)
        .await
        .unwrap();
    // The anonymization already has its customer when the departure starts.
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT FROM customers.deals WHERE id = $1 FOR UPDATE")
        .bind(deal.id())
        .execute(&mut *holder)
        .await
        .unwrap();
    let (erased, departed, ()) = tokio::join!(
        anonymize(&repository, &kept, NOW),
        async {
            wait_until_blocked(&pool, 1).await;
            let mut tx = pool.begin().await.unwrap();
            let properties = no_properties();
            hold_for_departure(&mut tx, &author, &leaver, properties.as_ref()).await
        },
        async {
            wait_until_blocked(&pool, 2).await;
            holder.rollback().await.unwrap();
        }
    );
    assert!(matches!(erased.unwrap(), AnonymizeResult::Anonymized(_)));
    departed.unwrap();
}

/// Both wait for the merge, which gives the anonymization one more record to take.
#[sqlx::test(migrations = "./migrations")]
async fn a_merge_an_anonymization_and_the_assistant_all_finish(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    for round in 0..10 {
        let gone = insert_contact(&pool, workspace_id, "Carla Exemplo").await;
        let kept = insert_contact(&pool, workspace_id, "Carla Exemplo").await;
        let contacts = [gone.id(), kept.id()];
        // The last write of the merge: it already holds the two.
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE kernel.outbox IN SHARE MODE")
            .execute(&mut *holder)
            .await
            .unwrap();
        let (merged, erased, locked, ()) = tokio::join!(
            merge(&repository, &kept, &gone),
            async {
                wait_until_blocked(&pool, 1).await;
                anonymize(&repository, &kept, NOW).await
            },
            async {
                wait_until_blocked(&pool, 2).await;
                let mut tx = pool.begin().await.unwrap();
                let ids = RecordIds {
                    contacts: &contacts,
                    deals: &[],
                };
                lock_records(&mut tx, workspace_id, ids).await
            },
            async {
                wait_until_blocked(&pool, 3).await;
                holder.rollback().await.unwrap();
            }
        );
        assert!(matches!(merged.unwrap(), MergeResult::Merged), "{round}");
        let erased = erased.unwrap();
        assert!(matches!(erased, AnonymizeResult::Anonymized(_)), "{round}");
        assert_eq!(locked.unwrap(), RecordLock::Moved, "{round}");
        let left: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM customers.contacts WHERE id = ANY ($1) AND anonymized_at IS NULL",
        )
        .bind(contacts)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(left, 0, "{round}");
    }
}

/// By (day of December 2025) and whether it is still valid.
async fn refer(pool: &PgPool, referred: &Contact, referrer: &Contact, day: i32, is_valid: bool) {
    sqlx::query(
        "INSERT INTO customers.referrals (workspace_id, contact_id, referrer_id, note, recorded_at, recorded_by_user_id, \
         invalidated_at, invalid_reason) \
         SELECT $1, $2, $3, 'Segredo nota', make_timestamptz(2025, 12, $4, 12, 0, 0), $1, \
         CASE WHEN NOT $5 THEN now() END, CASE WHEN NOT $5 THEN 'Segredo motivo' END",
    )
    .bind(referred.workspace_id())
    .bind(referred.id())
    .bind(referrer.id())
    .bind(day)
    .bind(is_valid)
    .execute(pool)
    .await
    .unwrap();
}

/// A change of the one who referred `referred`, with its reason.
async fn refer_changed(pool: &PgPool, referred: &Contact, before: &Contact, after: &Contact) {
    sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, contact_id, kind, body, details, occurred_at, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'referral_changed', 'Segredo troca', \
         jsonb_build_object('referral', jsonb_build_object('referrer_ids', jsonb_build_array($3::uuid, $4::uuid))), now(), now(), now())",
    )
    .bind(referred.workspace_id())
    .bind(referred.id())
    .bind(before.id())
    .bind(after.id())
    .execute(pool)
    .await
    .unwrap();
}

/// Who was referred, by whom, the day, and whether something typed is left.
async fn referrals_of(pool: &PgPool, workspace_id: Uuid) -> Vec<(Uuid, Uuid, i32, bool)> {
    sqlx::query_as(
        "SELECT contact_id, referrer_id, extract(day FROM recorded_at)::int, num_nonnulls(note, invalid_reason) > 0 \
         FROM customers.referrals WHERE workspace_id = $1 ORDER BY recorded_at",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_merge_keeps_the_older_valid_referral_and_never_one_of_the_person_by_themselves(
    pool: PgPool,
) {
    let repository = repository(&pool).await;
    for (days, valid, stays) in [
        ([Some(2), Some(1)], [true, true], Some(1)),
        ([Some(1), Some(2)], [true, true], Some(1)),
        ([Some(2), Some(1)], [true, false], Some(2)),
        ([Some(1), Some(2)], [false, false], Some(1)),
        ([None, Some(3)], [true, true], Some(3)),
        ([Some(3), None], [true, true], Some(3)),
        ([None, None], [true, true], None),
    ] {
        let workspace_id = Uuid::now_v7();
        let [kept, removed, rosa] = [
            insert_contact(&pool, workspace_id, "Fica").await,
            insert_contact(&pool, workspace_id, "Vai").await,
            insert_contact(&pool, workspace_id, "Rosa").await,
        ];
        for ((contact, day), is_valid) in [&kept, &removed].into_iter().zip(days).zip(valid) {
            if let Some(day) = day {
                refer(&pool, contact, &rosa, day, is_valid).await;
            }
        }
        merge(&repository, &kept, &removed).await.unwrap();
        let left: Vec<_> = stays
            .into_iter()
            .map(|day| (kept.id(), rosa.id(), day, true))
            .collect();
        assert_eq!(
            referrals_of(&pool, workspace_id).await,
            left,
            "{days:?} {valid:?}"
        );
    }

    for removed_referred_kept in [true, false] {
        let workspace_id = Uuid::now_v7();
        let [kept, removed, teo] = [
            insert_contact(&pool, workspace_id, "Fica").await,
            insert_contact(&pool, workspace_id, "Vai").await,
            insert_contact(&pool, workspace_id, "Téo").await,
        ];
        let (referred, referrer) = match removed_referred_kept {
            true => (&kept, &removed),
            false => (&removed, &kept),
        };
        refer(&pool, referred, referrer, 1, true).await;
        refer(&pool, &teo, &removed, 2, true).await;
        merge(&repository, &kept, &removed).await.unwrap();
        let left = [(teo.id(), kept.id(), 2, true)];
        assert_eq!(referrals_of(&pool, workspace_id).await, left);
    }
}

/// Of the referral that moves with either of its customers.
#[sqlx::test(migrations = "./migrations")]
async fn a_merge_by_somebody_else_counts_as_written_by_them(pool: PgPool) {
    let repository = repository(&pool).await;
    for (removes_referred, by_who_recorded) in
        [(true, false), (false, false), (true, true), (false, true)]
    {
        let workspace_id = Uuid::now_v7();
        let [kept, removed, rosa] = [
            insert_contact(&pool, workspace_id, "Fica").await,
            insert_contact(&pool, workspace_id, "Vai").await,
            insert_contact(&pool, workspace_id, "Rosa").await,
        ];
        let (referred, referrer) = match removes_referred {
            true => (&removed, &rosa),
            false => (&rosa, &removed),
        };
        refer(&pool, referred, referrer, 1, true).await;
        if by_who_recorded {
            // `refer` records it as somebody with the id of the account.
            let mut conn = pool.acquire().await.unwrap();
            let pair = (kept.id(), removed.id());
            referrals::merge(&mut conn, workspace_id, workspace_id, pair.0, pair.1)
                .await
                .unwrap();
        } else {
            merge(&repository, &kept, &removed).await.unwrap();
        }
        let left: Vec<(bool, i64)> = sqlx::query_as(
            "SELECT has_other_author, version::bigint FROM customers.referrals WHERE workspace_id = $1",
        )
        .bind(workspace_id)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(left, [(!by_who_recorded, 2)], "{removes_referred}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn anonymizing_erases_the_referral_received_and_what_was_typed_in_the_ones_made(
    pool: PgPool,
) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let [rosa, old_rosa, davi, teo] = [
        insert_contact(&pool, workspace_id, "Rosa").await,
        insert_contact(&pool, workspace_id, "Rosa Antiga").await,
        insert_contact(&pool, workspace_id, "Davi").await,
        insert_contact(&pool, workspace_id, "Téo").await,
    ];
    refer(&pool, &rosa, &teo, 1, true).await;
    refer(&pool, &davi, &old_rosa, 2, false).await;
    refer_changed(&pool, &teo, &old_rosa, &davi).await;
    refer_changed(&pool, &teo, &davi, &davi).await;
    merge(&repository, &rosa, &old_rosa).await.unwrap();
    let rosa = current(&pool, &rosa).await;

    let result = anonymize(&repository, &rosa, NOW).await.unwrap();
    assert!(matches!(result, AnonymizeResult::Anonymized { .. }));

    let left = [(davi.id(), rosa.id(), 2, false)];
    assert_eq!(referrals_of(&pool, workspace_id).await, left);
    let reasons: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT body FROM customers.activities WHERE kind = 'referral_changed' ORDER BY body NULLS FIRST",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(reasons, [None, Some("Segredo troca".into())]);

    let result = anonymize(&repository, &davi, NOW).await.unwrap();
    assert!(matches!(result, AnonymizeResult::Anonymized { .. }));
    assert!(referrals_of(&pool, workspace_id).await.is_empty());
    let stored = dump(&pool, workspace_id).await;
    assert!(!stored.contains("segredo"), "{stored}");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_export_tells_of_the_referrals_without_a_name(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let [rosa, davi] = [
        insert_contact(&pool, workspace_id, "Rosa").await,
        insert_contact(&pool, workspace_id, "Davi").await,
    ];
    refer(&pool, &davi, &rosa, 1, false).await;
    refer_changed(&pool, &davi, &rosa, &rosa).await;
    let export = async |scope: Scope, contact: &Contact| {
        let audit = contact_revealed(&actor(workspace_id, &[]), contact.id(), "export").unwrap();
        repository.export(scope, contact.id(), audit).await.unwrap()
    };
    let everything = Scope::everything_in(workspace_id);

    let referred = export(everything, &davi).await;
    let referral = referred.referral.unwrap();
    assert_eq!(referral.note.as_deref(), Some("Segredo nota"));
    assert_eq!(referral.invalid_reason.as_deref(), Some("Segredo motivo"));
    assert_eq!(
        referred.activities[0].item.text.as_deref(),
        Some("Segredo troca")
    );
    assert!(referred.referrals_made.is_empty());
    let referrer = export(everything, &rosa).await;
    assert!(referrer.referral.is_none() && referrer.activities.is_empty());
    let [made] = referrer.referrals_made.as_slice() else {
        panic!("one referral made");
    };
    assert_eq!(
        made.state,
        crate::enterprise::entities::ReferralState::Invalid
    );

    // Who does not see who referred exports only that there was one.
    let bia = crate::test_support::broker(workspace_id);
    sqlx::query(
        "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = $2 WHERE id = $1",
    )
    .bind(davi.id())
    .bind(bia.agency_member_id())
    .execute(&pool)
    .await
    .unwrap();
    let hidden = export((&bia).into(), &davi).await;
    let referral = hidden.referral.unwrap();
    assert_eq!((referral.note, referral.invalid_reason), (None, None));
    assert_eq!(hidden.activities[0].item.text, None);
}

/// Two customers who referred each other, each with a change of it in the history, and who each is merged into.
#[sqlx::test(migrations = "./migrations")]
async fn two_customers_who_referred_each_other_change_at_the_same_time(pool: PgPool) {
    let repository = repository(&pool).await;
    // Which of them is merged, instead of anonymized, and which request comes first.
    for (are_merged, first) in [
        ([false, true], 0),
        ([false, true], 1),
        ([true, false], 0),
        ([true, false], 1),
        ([false, false], 0),
        ([false, false], 1),
        ([true, true], 0),
        ([true, true], 1),
    ] {
        let workspace_id = Uuid::now_v7();
        let pair = [
            insert_contact(&pool, workspace_id, "Ana").await,
            insert_contact(&pool, workspace_id, "Bia").await,
        ];
        let kept = [
            insert_contact(&pool, workspace_id, "Ana que fica").await,
            insert_contact(&pool, workspace_id, "Bia que fica").await,
        ];
        for (day, one, other) in [(1, 0, 1), (2, 1, 0)] {
            refer(&pool, &pair[one], &pair[other], day, true).await;
            refer_changed(&pool, &pair[one], &kept[one], &pair[other]).await;
        }
        let change = async |one: usize| {
            if are_merged[one] {
                merge(&repository, &kept[one], &pair[one]).await.map(drop)
            } else {
                anonymize(&repository, &pair[one], NOW).await.map(drop)
            }
        };
        // Both wait on the referral that the first one received, each with what it took before.
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT FROM customers.referrals WHERE contact_id = $1 FOR UPDATE")
            .bind(pair[first].id())
            .execute(&mut *holder)
            .await
            .unwrap();
        let second = async {
            wait_until_blocked(&pool, 1).await;
            change(1 - first).await
        };
        let release = async {
            wait_until_blocked(&pool, 2).await;
            holder.rollback().await.unwrap();
        };
        let (one, other, ()) = tokio::join!(change(first), second, release);
        assert!(
            one.is_ok() && other.is_ok(),
            "{are_merged:?} {first}: {one:?} {other:?}"
        );
        let now_is = |one: usize| {
            if are_merged[one] {
                &kept[one]
            } else {
                &pair[one]
            }
            .id()
        };
        let left: Vec<_> = [(1, 0, 1), (2, 1, 0)]
            .into_iter()
            .filter(|(_, one, _)| are_merged[*one])
            .map(|(day, one, other)| (now_is(one), now_is(other), day, are_merged[other]))
            .collect();
        assert_eq!(
            referrals_of(&pool, workspace_id).await,
            left,
            "{are_merged:?} {first}"
        );
    }
}

/// The referrals were removed, and what is left of them is the history of each, stored in the opposite order of the ids.
#[sqlx::test(migrations = "./migrations")]
async fn two_customers_only_in_the_history_of_each_other_change_at_the_same_time(pool: PgPool) {
    let repository = repository(&pool).await;
    for (is_merged, place) in [(false, 0), (false, 1), (true, 0), (true, 1_i64)] {
        let workspace_id = Uuid::now_v7();
        let ana = insert_contact(&pool, workspace_id, "Ana").await;
        let bia = insert_contact(&pool, workspace_id, "Bia").await;
        let kept = insert_contact(&pool, workspace_id, "Bia que fica").await;
        for (referred, referrer) in [(&ana, &bia), (&bia, &ana)] {
            for _ in 0..2 {
                refer_changed(&pool, referred, &kept, referrer).await;
            }
        }
        // Stored from the last id to the first, and the ones of Ana have the first ids.
        let changes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM customers.activities WHERE workspace_id = $1 ORDER BY contact_id DESC",
        )
        .bind(workspace_id)
        .fetch_all(&pool)
        .await
        .unwrap();
        let mut ids: Vec<Uuid> = changes.iter().map(|_| Uuid::now_v7()).collect();
        ids.sort_unstable_by(|one, other| other.cmp(one));
        for (change, id) in changes.into_iter().zip(ids) {
            sqlx::query("UPDATE customers.activities SET id = $2, occurred_at = $3 WHERE id = $1")
                .bind(change)
                .bind(id)
                .bind(NOW)
                .execute(&pool)
                .await
                .unwrap();
        }
        // The merge changes only the history of Bia.
        let held = if is_merged { &bia } else { &ana };
        let mut holder = pool.begin().await.unwrap();
        sqlx::query(
            "SELECT FROM customers.activities WHERE id = (SELECT id FROM customers.activities \
             WHERE contact_id = $1 ORDER BY id LIMIT 1 OFFSET $2) FOR UPDATE",
        )
        .bind(held.id())
        .bind(place)
        .execute(&mut *holder)
        .await
        .unwrap();
        let second = async {
            wait_until_blocked(&pool, 1).await;
            if is_merged {
                merge(&repository, &kept, &bia).await.map(drop)
            } else {
                anonymize(&repository, &bia, NOW).await.map(drop)
            }
        };
        let release = async {
            wait_until_blocked(&pool, 2).await;
            holder.rollback().await.unwrap();
        };
        let (one, other, ()) = tokio::join!(anonymize(&repository, &ana, NOW), second, release);
        assert!(
            one.is_ok() && other.is_ok(),
            "{is_merged} {place}: {:?} {other:?}",
            one.map(drop)
        );
        let typed: i64 = sqlx::query_scalar(
            "SELECT count(body) FROM customers.activities WHERE workspace_id = $1",
        )
        .bind(workspace_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(typed, 0, "{is_merged} {place}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_erasure_clears_the_history_of_the_person_and_what_mentions_them_only_in_their_account(
    pool: PgPool,
) {
    let repository = repository(&pool).await;
    let (workspace_id, other_id) = (Uuid::now_v7(), Uuid::now_v7());
    let [ana, merged, bia, caio] = [
        insert_contact(&pool, workspace_id, "Ana").await,
        insert_contact(&pool, workspace_id, "Ana repetida").await,
        insert_contact(&pool, workspace_id, "Bia").await,
        insert_contact(&pool, workspace_id, "Caio").await,
    ];
    let stranger = insert_contact(&pool, other_id, "De outra conta").await;
    refer_changed(&pool, &ana, &bia, &caio).await;
    refer_changed(&pool, &bia, &ana, &caio).await;
    refer_changed(&pool, &caio, &bia, &merged).await;
    refer_changed(&pool, &bia, &caio, &caio).await;
    // A line of another account is never of this person, whatever it mentions.
    refer_changed(&pool, &stranger, &ana, &merged).await;
    merge(&repository, &ana, &merged).await.unwrap();
    let ana = current(&pool, &ana).await;
    anonymize(&repository, &ana, NOW).await.unwrap();

    let left: Vec<(String, bool, i64)> = sqlx::query_as(
        "SELECT c.name, a.body IS NULL, a.version FROM customers.activities a \
         JOIN customers.contacts c ON c.id = a.contact_id ORDER BY c.name, a.version",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let left: Vec<_> = left
        .iter()
        .map(|(name, is_clear, version)| (name.as_str(), *is_clear, *version))
        .collect();
    assert_eq!(
        left,
        [
            ("Bia", false, 1),
            ("Bia", true, 2),
            ("Caio", true, 2),
            ("De outra conta", false, 1),
            ("Pessoa removida", true, 2),
        ]
    );
}

/// Recorded by somebody with the id of the account. Each `text` is a district, which only its search has.
async fn searches(pool: &PgPool, contact: &Contact, text: Option<&str>, version: i64) {
    sqlx::query(
        "INSERT INTO customers.property_searches (workspace_id, contact_id, state, city, districts, categories, \
         recorded_by_user_id, updated_at, version) \
         SELECT $1, $2, CASE WHEN $3::text IS NOT NULL THEN 'GO' END, CASE WHEN $3 IS NOT NULL THEN 'Goiânia' END, \
         array_remove(ARRAY[$3], NULL), '{}', $1, now(), $4",
    )
    .bind(contact.workspace_id())
    .bind(contact.id())
    .bind(text)
    .bind(version)
    .execute(pool)
    .await
    .unwrap();
}

type LeftSearch = (Uuid, Vec<String>, i64, bool);

async fn searches_of(pool: &PgPool, workspace_id: Uuid) -> Vec<LeftSearch> {
    sqlx::query_as(
        "SELECT contact_id, districts, version, has_other_author FROM customers.property_searches \
         WHERE workspace_id = $1",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// What each one of the merge has: nothing, a search that was emptied, or one with a district.
#[sqlx::test(migrations = "./migrations")]
async fn a_merge_keeps_the_search_of_who_stays_or_takes_the_other_when_there_is_none(pool: PgPool) {
    let repository = repository(&pool).await;
    for (of_kept, of_removed, expected) in [
        (Some(Some("Fica")), Some(Some("Vai")), Some(("Fica", 3))),
        (Some(Some("Fica")), None, Some(("Fica", 3))),
        (None, Some(Some("Vai")), Some(("Vai", 6))),
        (Some(None), Some(Some("Vai")), Some(("Vai", 9))),
        (Some(Some("Fica")), Some(None), Some(("Fica", 3))),
        (None, Some(None), None),
        (None, None, None),
    ] {
        let workspace_id = Uuid::now_v7();
        let kept = insert_contact(&pool, workspace_id, "Fica").await;
        let removed = insert_contact(&pool, workspace_id, "Vai").await;
        for (contact, search, version) in [(&kept, of_kept, 3), (&removed, of_removed, 5)] {
            if let Some(text) = search {
                searches(&pool, contact, text, version).await;
            }
        }
        merge(&repository, &kept, &removed).await.unwrap();
        let left = searches_of(&pool, workspace_id).await;
        let expected: Vec<_> = expected
            .into_iter()
            // Who merged is not who recorded it, and only what moved was written by them.
            .map(|(text, version)| (kept.id(), vec![text.to_string()], version, text == "Vai"))
            .collect();
        assert_eq!(left, expected, "{of_kept:?} {of_removed:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn in_a_merge_only_comprar_never_deletes_a_complete_search(pool: PgPool) {
    let repository = repository(&pool).await;
    for (of_kept, of_removed, expected) in [
        (None, Some("Vai"), (Some("Vai"), "rent", 9)),
        (Some("Fica"), None, (Some("Fica"), "sale", 3)),
        (None, None, (None, "sale", 3)),
    ] {
        let workspace_id = Uuid::now_v7();
        let kept = insert_contact(&pool, workspace_id, "Fica").await;
        let removed = insert_contact(&pool, workspace_id, "Vai").await;
        for (contact, text, version, purpose) in [
            (&kept, of_kept, 3, "sale"),
            (&removed, of_removed, 5, "rent"),
        ] {
            searches(&pool, contact, text, version).await;
            let said = "UPDATE customers.property_searches SET purpose = $2 WHERE contact_id = $1";
            let said = sqlx::query(said).bind(contact.id()).bind(purpose);
            said.execute(&pool).await.unwrap();
        }
        merge(&repository, &kept, &removed).await.unwrap();
        let left: Vec<(Uuid, Option<String>, String, i64)> = sqlx::query_as(
            "SELECT contact_id, districts[1], purpose, version FROM customers.property_searches \
             WHERE workspace_id = $1",
        )
        .bind(workspace_id)
        .fetch_all(&pool)
        .await
        .unwrap();
        let (text, purpose, version) = expected;
        let expected = (kept.id(), text.map(String::from), purpose.into(), version);
        assert_eq!(left, [expected], "{of_kept:?} {of_removed:?}");
    }
}

/// Who merges and recorded it is its only author still.
#[sqlx::test(migrations = "./migrations")]
async fn a_search_taken_in_a_merge_by_who_recorded_it_has_no_other_author(pool: PgPool) {
    let repository = repository(&pool).await;
    let author = actor(Uuid::now_v7(), &[]);
    let workspace_id = author.workspace_id();
    let kept = insert_contact(&pool, workspace_id, "Fica").await;
    let removed = insert_contact(&pool, workspace_id, "Vai").await;
    searches(&pool, &removed, Some("Vai"), 5).await;
    sqlx::query("UPDATE customers.property_searches SET recorded_by_user_id = $1")
        .bind(author.user_id())
        .execute(&pool)
        .await
        .unwrap();
    merge_as(&author, &repository, &kept, &removed)
        .await
        .unwrap();
    let left = searches_of(&pool, workspace_id).await;
    assert_eq!(left, [(kept.id(), vec!["Vai".to_string()], 6, false)]);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_search_is_exported_whole_and_erased_with_the_person(pool: PgPool) {
    let repository = repository(&pool).await;
    let workspace_id = Uuid::now_v7();
    let eva = insert_contact(&pool, workspace_id, "Eva Inventada").await;
    let merged = insert_contact(&pool, workspace_id, "Eva Repetida").await;
    merge(&repository, &eva, &merged).await.unwrap();
    searches(&pool, &eva, Some("Segredo bairro"), 1).await;
    let audit = contact_revealed(&actor(workspace_id, &[]), eva.id(), "export").unwrap();
    let everything = Scope::everything_in(workspace_id);
    let export = repository
        .export(everything, eva.id(), audit)
        .await
        .unwrap();
    let search = export.property_search.unwrap();
    assert_eq!(search.districts, ["Segredo bairro"]);
    assert_eq!(search.city.as_deref(), Some("Goiânia"));

    let eva = current(&pool, &eva).await;
    let result = anonymize(&repository, &eva, NOW).await.unwrap();
    assert!(matches!(result, AnonymizeResult::Anonymized { .. }));
    assert!(searches_of(&pool, workspace_id).await.is_empty());
    let stored = dump(&pool, workspace_id).await;
    assert!(!stored.contains("segredo"), "{stored}");
}
