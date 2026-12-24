use sqlx::PgPool;

/// What a departure does with each column of a customer of the broker. The conditions of each record
/// (who wrote it, who sent the file, who else is in the deal) are in `entities/departure.rs`. What
/// goes on a condition stays when nobody can say that it is met: a block needs a fact of the broker,
/// and a loss reason needs that they marked it as lost, with nobody left out of the deal.
/// Ids, versions and dates of the record stay: the copy has its own.
struct Decided {
    table: &'static str,
    goes: &'static str,
    goes_on_a_condition: &'static str,
    stays: &'static str,
}

const DECIDED: &[Decided] = &[
    Decided {
        table: "activities",
        goes: "amount_cents body details kind occurred_at",
        goes_on_a_condition: "",
        stays: "author_id contact_id created_at deal_id deleted_at id updated_at version workspace_id",
    },
    Decided {
        table: "arrivals",
        goes: "",
        goes_on_a_condition: "",
        stays: "arrived_at changes contact_id documents_erased_on files_may_name_others missing_files package_id repeated_document_of reviewed_at told_at workspace_id",
    },
    // What who left recorded for a customer, which only the agency answers.
    Decided {
        table: "broker_requests",
        goes: "",
        goes_on_a_condition: "",
        stays: "answer answered_at answered_by_member_id answered_by_user_id contact_id created_at customer_name departure_id id kind note refuse_reason told_on waits_for_copy workspace_id",
    },
    Decided {
        table: "contact_data_facts",
        goes: "",
        goes_on_a_condition: "kept_value",
        stays: "block contact_id member_id recorded_at replaced_at workspace_id",
    },
    Decided {
        table: "contact_documents",
        goes: "content_type file_name kind size_bytes storage_key",
        goes_on_a_condition: "",
        stays: "contact_id created_at deal_id deleted_at id sender_member_id updated_at workspace_id",
    },
    Decided {
        table: "contact_labels",
        goes: "label_id",
        goes_on_a_condition: "",
        stays: "contact_id workspace_id",
    },
    Decided {
        table: "contacts",
        goes: "contact_type email first_contact_on name profiles source whatsapp",
        goes_on_a_condition: "birth_date city complement district document document_type marital_status profession rg rg_issuer state street street_number zip_code",
        stays: "anonymized_at assignee_member_id created_at deleted_at external_reference id legal_basis merged_into_id name_key notes owner_member_id ownership ownership_reviewed_as_repeated ownership_reviewed_at transferred_at updated_at version workspace_id",
    },
    Decided {
        table: "deal_assignees",
        goes: "",
        goes_on_a_condition: "",
        stays: "deal_id position user_id workspace_id",
    },
    Decided {
        table: "deal_checklist_items",
        goes: "",
        goes_on_a_condition: "",
        stays: "created_at deal_id deleted_at done id position text updated_at version workspace_id",
    },
    Decided {
        table: "deal_labels",
        goes: "label_id",
        goes_on_a_condition: "",
        stays: "deal_id workspace_id",
    },
    Decided {
        table: "deal_parties",
        goes: "position role",
        goes_on_a_condition: "",
        stays: "contact_id deal_id workspace_id",
    },
    Decided {
        table: "deals",
        goes: "development due_on floor_plan property_title property_type property_use stage_id value_cents",
        goes_on_a_condition: "loss_reason",
        stays: "closed_on closing_id contract_url created_at deleted_at description external_reference fee_cents fee_percentage id position possible_duplicate transferred_at updated_at version workspace_id",
    },
    Decided {
        table: "departure_commissions",
        goes: "",
        goes_on_a_condition: "",
        stays: "amount_cents answer answered_at deal_id departure_id id percentage recorded_at recorded_by_member_id workspace_id",
    },
    Decided {
        table: "departure_contacts",
        goes: "",
        goes_on_a_condition: "",
        stays: "contact_id departure_id left_at workspace_id",
    },
    Decided {
        table: "departure_contests",
        goes: "",
        goes_on_a_condition: "",
        stays: "amount_cents answer answered_at answered_by_member_id contested_at deal_id departure_id percentage reason workspace_id",
    },
    Decided {
        table: "departure_deals",
        goes: "",
        goes_on_a_condition: "",
        stays: "deal_id departure_id ended_as ended_at follows_the_broker held_by_documentation held_by_proposal held_until status was_seen workspace_id",
    },
    Decided {
        table: "departure_fields",
        goes: "",
        goes_on_a_condition: "value",
        stays: "block changed_on contact_id departure_id workspace_id",
    },
    Decided {
        table: "departure_files",
        goes: "",
        goes_on_a_condition: "",
        stays: "contact_id departure_id document_id workspace_id",
    },
    Decided {
        table: "departure_follow_ups",
        goes: "",
        goes_on_a_condition: "",
        stays: "departure_id follow_up_id workspace_id",
    },
    // The copy itself, on the way.
    Decided {
        table: "departure_package_deals",
        goes: "",
        goes_on_a_condition: "",
        stays: "arrived_as content deal_id departure_id workspace_id",
    },
    Decided {
        table: "departure_package_fields",
        goes: "",
        goes_on_a_condition: "",
        stays: "block changed_on package_id value workspace_id",
    },
    Decided {
        table: "departure_package_files",
        goes: "",
        goes_on_a_condition: "",
        stays: "details document_id id package_id sha256 storage_key workspace_id",
    },
    Decided {
        table: "departure_packages",
        goes: "",
        goes_on_a_condition: "",
        stays: "arrived_at checked_at contact_id content departure_id documents_erased_on erased_at erased_blocks id refused_since told_days warned_on workspace_id",
    },
    // What the customer asked for, which the page of the departure shows.
    Decided {
        table: "departure_requests",
        goes: "",
        goes_on_a_condition: "",
        stays: "answer answer_at_most answer_until answered_at block contact_id contest_reason contested_before copy_erased_at created_at customer_name departure_id document_id erasure_request_id id kind next_tell_at note recorded_by_member_id recorded_by_user_id tell_attempts told_at waits_for_hold workspace_id",
    },
    Decided {
        table: "departure_settlements",
        goes: "",
        goes_on_a_condition: "",
        stays: "contestable_as contestable_on deal_id departure_id property_title takes_commission was_seen workspace_id",
    },
    Decided {
        table: "departure_wait_emails",
        goes: "",
        goes_on_a_condition: "",
        stays: "attempts day id next_attempt_at provider_worked sent_at user_id",
    },
    Decided {
        table: "departures",
        goes: "",
        goes_on_a_condition: "",
        stays: "ended_by_member_id hold_days id left_at member_id next_tell_at tell_attempts told_at user_id workspace_id",
    },
    // What the agency answered about its own 5 years, and who answered.
    Decided {
        table: "erasure_closings",
        goes: "",
        goes_on_a_condition: "",
        stays: "closed_by_member_id closing_id confirmed_at confirmed_by_member_id deal_id recorded_at request_id workspace_id",
    },
    Decided {
        table: "erasure_request_emails",
        goes: "",
        goes_on_a_condition: "",
        stays: "attempts contact_id day id member_id next_attempt_at sent_at workspace_id",
    },
    Decided {
        table: "erasure_requests",
        goes: "",
        goes_on_a_condition: "",
        stays: "agreed_at attach_until attached_at attached_by_member_id attachment_key attachment_sha256 block broker_member_id cancelled_by_member_id closed_at closing_refused_at closing_refused_by_member_id contact_id contest_reason contest_until contested_at contested_by_member_id created_at departed_at document_id id question_since question_told_on reason requested_by_member_id requested_by_user_id retained_until status target term_told_at workspace_id",
    },
    Decided {
        table: "follow_ups",
        goes: "action completed_at due_on due_time",
        goes_on_a_condition: "",
        stays: "assignee_id contact_id created_at deal_id deleted_at id updated_at workspace_id",
    },
    Decided {
        table: "hold_facts",
        goes: "",
        goes_on_a_condition: "",
        stays: "activity_id deal_id ended_at ended_by_member_id id member_id reason recorded_at workspace_id",
    },
    Decided {
        table: "labels",
        goes: "color name",
        goes_on_a_condition: "",
        stays: "created_at deleted_at id name_key updated_at workspace_id",
    },
    Decided {
        table: "lead_form_consents",
        goes: "",
        goes_on_a_condition: "",
        stays: "created_at form_id notice policy_name policy_url text version workspace_id",
    },
    Decided {
        table: "lead_forms",
        goes: "",
        goes_on_a_condition: "",
        stays: "consent_version created_at id intent is_active name public_key sites updated_at version workspace_id",
    },
    Decided {
        table: "lead_submissions",
        goes: "",
        goes_on_a_condition: "",
        stays: "accepted_at consent_version form_id lead_id page_url submission_id workspace_id",
    },
    Decided {
        table: "leads",
        goes: "desired_installment_cents down_payment_cents intent property_of_interest received_at",
        goes_on_a_condition: "",
        stays: "campaign contact_id created_at deal_id deleted_at external_reference id message source updated_at utm_campaign utm_content utm_medium utm_source utm_term version workspace_id",
    },
    Decided {
        table: "owner_notice_emails",
        goes: "",
        goes_on_a_condition: "",
        stays: "attempts day id member_id next_attempt_at sent_at workspace_id",
    },
    Decided {
        table: "owner_notices",
        goes: "",
        goes_on_a_condition: "",
        stays: "actor_member_id contact_id deal_id emailed_on fields id kind member_id occurred_at previous_value removed_user_ids seen_at workspace_id",
    },
    Decided {
        table: "ownership_requests",
        goes: "",
        goes_on_a_condition: "",
        stays: "answered_at answered_by_member_id contact_id created_at from_member_id id reason requested_by_member_id side status to_member_id workspace_id",
    },
    Decided {
        table: "stages",
        goes: "kind name",
        goes_on_a_condition: "",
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
            let mut columns: Vec<_> = [decided.goes, decided.goes_on_a_condition, decided.stays]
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
