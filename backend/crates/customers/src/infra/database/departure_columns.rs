use sqlx::PgPool;

/// What a departure does with each column of a customer of the broker. The conditions of each record
/// (who wrote it, who sent the file, who else is in the deal) are in `entities/departure.rs`.
/// Ids, versions and dates of the record stay: the copy has its own.
struct Decided {
    table: &'static str,
    goes: &'static str,
    goes_with_a_fact: &'static str,
    stays: &'static str,
}

const DECIDED: &[Decided] = &[
    Decided {
        table: "activities",
        goes: "amount_cents body details kind occurred_at",
        goes_with_a_fact: "",
        stays: "author_id contact_id created_at deal_id deleted_at id updated_at version workspace_id",
    },
    Decided {
        table: "contact_data_facts",
        goes: "",
        goes_with_a_fact: "kept_value",
        stays: "block contact_id member_id recorded_at replaced_at workspace_id",
    },
    Decided {
        table: "contact_documents",
        goes: "content_type file_name kind size_bytes storage_key",
        goes_with_a_fact: "",
        stays: "contact_id created_at deal_id deleted_at id sender_member_id updated_at workspace_id",
    },
    Decided {
        table: "contact_labels",
        goes: "label_id",
        goes_with_a_fact: "",
        stays: "contact_id workspace_id",
    },
    Decided {
        table: "contacts",
        goes: "contact_type email first_contact_on name profiles source whatsapp",
        goes_with_a_fact: "birth_date city complement district document document_type marital_status profession rg rg_issuer state street street_number zip_code",
        stays: "anonymized_at assignee_member_id created_at deleted_at external_reference id legal_basis merged_into_id name_key notes owner_member_id ownership ownership_reviewed_as_repeated ownership_reviewed_at transferred_at updated_at version workspace_id",
    },
    Decided {
        table: "deal_assignees",
        goes: "",
        goes_with_a_fact: "",
        stays: "deal_id position user_id workspace_id",
    },
    Decided {
        table: "deal_checklist_items",
        goes: "",
        goes_with_a_fact: "",
        stays: "created_at deal_id deleted_at done id position text updated_at version workspace_id",
    },
    Decided {
        table: "deal_labels",
        goes: "label_id",
        goes_with_a_fact: "",
        stays: "deal_id workspace_id",
    },
    Decided {
        table: "deal_parties",
        goes: "position role",
        goes_with_a_fact: "",
        stays: "contact_id deal_id workspace_id",
    },
    Decided {
        table: "deals",
        goes: "development due_on floor_plan loss_reason property_title property_type property_use stage_id value_cents",
        goes_with_a_fact: "",
        stays: "closed_on closing_id contract_url created_at deleted_at description external_reference fee_cents fee_percentage id position possible_duplicate transferred_at updated_at version workspace_id",
    },
    // What the agency answered about its own 5 years, and who answered.
    Decided {
        table: "erasure_closings",
        goes: "",
        goes_with_a_fact: "",
        stays: "closed_by_member_id closing_id confirmed_at confirmed_by_member_id deal_id recorded_at request_id workspace_id",
    },
    Decided {
        table: "erasure_request_emails",
        goes: "",
        goes_with_a_fact: "",
        stays: "attempts contact_id day id member_id next_attempt_at sent_at workspace_id",
    },
    Decided {
        table: "erasure_requests",
        goes: "",
        goes_with_a_fact: "",
        stays: "attach_until attached_at attached_by_member_id attachment_key attachment_sha256 block broker_member_id cancelled_by_member_id closed_at closing_refused_at closing_refused_by_member_id contact_id contest_reason contest_until contested_at contested_by_member_id created_at document_id id question_since question_told_on reason requested_by_member_id requested_by_user_id retained_until status target term_told_at workspace_id",
    },
    Decided {
        table: "follow_ups",
        goes: "action completed_at due_on due_time",
        goes_with_a_fact: "",
        stays: "assignee_id contact_id created_at deal_id deleted_at id updated_at workspace_id",
    },
    Decided {
        table: "hold_facts",
        goes: "",
        goes_with_a_fact: "",
        stays: "activity_id deal_id ended_at ended_by_member_id id member_id reason recorded_at workspace_id",
    },
    Decided {
        table: "labels",
        goes: "color name",
        goes_with_a_fact: "",
        stays: "created_at deleted_at id name_key updated_at workspace_id",
    },
    Decided {
        table: "lead_form_consents",
        goes: "",
        goes_with_a_fact: "",
        stays: "created_at form_id notice policy_name policy_url text version workspace_id",
    },
    Decided {
        table: "lead_forms",
        goes: "",
        goes_with_a_fact: "",
        stays: "consent_version created_at id intent is_active name public_key sites updated_at version workspace_id",
    },
    Decided {
        table: "lead_submissions",
        goes: "",
        goes_with_a_fact: "",
        stays: "accepted_at consent_version form_id lead_id page_url submission_id workspace_id",
    },
    Decided {
        table: "leads",
        goes: "desired_installment_cents down_payment_cents intent property_of_interest received_at",
        goes_with_a_fact: "",
        stays: "campaign contact_id created_at deal_id deleted_at external_reference id message source updated_at utm_campaign utm_content utm_medium utm_source utm_term version workspace_id",
    },
    Decided {
        table: "owner_notice_emails",
        goes: "",
        goes_with_a_fact: "",
        stays: "attempts day id member_id next_attempt_at sent_at workspace_id",
    },
    Decided {
        table: "owner_notices",
        goes: "",
        goes_with_a_fact: "",
        stays: "actor_member_id contact_id deal_id emailed_on fields id kind member_id occurred_at previous_value removed_user_ids seen_at workspace_id",
    },
    Decided {
        table: "ownership_requests",
        goes: "",
        goes_with_a_fact: "",
        stays: "answered_at answered_by_member_id contact_id created_at from_member_id id reason requested_by_member_id side status to_member_id workspace_id",
    },
    Decided {
        table: "stages",
        goes: "kind name",
        goes_with_a_fact: "",
        stays: "created_at deleted_at id name_key position updated_at workspace_id",
    },
];

#[sqlx::test(migrations = "./migrations")]
async fn every_column_was_decided_for_the_departure_of_a_broker(pool: PgPool) {
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, string_agg(column_name, ' ' ORDER BY column_name COLLATE \"C\") \
         FROM information_schema.columns \
         WHERE table_schema = 'customers' AND table_name <> '_sqlx_migrations' GROUP BY table_name \
         ORDER BY table_name COLLATE \"C\"",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let decided: Vec<(String, String)> = DECIDED
        .iter()
        .map(|decided| {
            let mut columns: Vec<_> = [decided.goes, decided.goes_with_a_fact, decided.stays]
                .into_iter()
                .flat_map(str::split_whitespace)
                .collect();
            columns.sort_unstable();
            (decided.table.to_string(), columns.join(" "))
        })
        .collect();

    assert_eq!(
        columns, decided,
        "a new table or column of customers: decide whether it goes with a broker who leaves, in \
         docs/product/accounts-and-team.md (What the broker may take) and here"
    );
}
