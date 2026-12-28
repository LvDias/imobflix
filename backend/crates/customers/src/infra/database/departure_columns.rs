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
        stays: "action_id action_user_id author_id contact_id created_at deal_id deleted_at id updated_at version workspace_id",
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
    // Only of properties, which an agency does not have yet.
    Decided {
        table: "closing_owners",
        goes: "",
        goes_on_a_condition: "",
        stays: "closing_id contact_id deal_id recorded_at workspace_id",
    },
    // Ids of items of the properties, only for the routine of the agency that keeps the request.
    Decided {
        table: "confirmed_erasures",
        goes: "",
        goes_on_a_condition: "",
        stays: "contact_id item_id kind workspace_id",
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
    // The texts of the agency, about no customer. Who leaves copies one while they are in.
    Decided {
        table: "contract_templates",
        goes: "",
        goes_on_a_condition: "",
        stays: "action_id created_at deleted_at id kind name text updated_at version workspace_id",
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
        goes: "development due_on floor_plan property_title property_type property_use simple_stage_since stage_id value_cents",
        goes_on_a_condition: "loss_reason lost_on",
        stays: "action_content_hash action_hash action_user_id closed_on closing_id contract_url created_at deleted_at description development_id external_reference fee_cents fee_percentage floor_plan_id id position possible_duplicate property_id transferred_at unit_id updated_at version workspace_id",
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
        stays: "contact_id departure_id document_hash items_told_on left_at original_erased_at workspace_id",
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
    // Only for the operation: ids, and who decided.
    Decided {
        table: "departure_losses",
        goes: "",
        goes_on_a_condition: "",
        stays: "contact_id decided_at decided_by departure_id document_id ended_at files id reason workspace_id",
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
    // The copy of the ones that go, on the way until both customers arrive.
    Decided {
        table: "departure_referrals",
        goes: "",
        goes_on_a_condition: "",
        stays: "contact_id content departure_id referrer_id workspace_id",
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
    // Ids of accounts that no longer exist, only for the cleanup of the files.
    Decided {
        table: "erased_accounts",
        goes: "",
        goes_on_a_condition: "",
        stays: "workspace_id",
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
        stays: "agreed_at attach_until attached_at attached_by_member_id attachment_key attachment_sha256 block broker_member_id cancelled_by_member_id closed_at closing_refused_at closing_refused_by_member_id contact_id contest_reason contest_until contested_at contested_by_member_id created_at departed_at document_id id items_since items_told_on question_since question_told_on reason requested_by_member_id requested_by_user_id retained_until status target term_told_at workspace_id",
    },
    Decided {
        table: "follow_ups",
        goes: "action completed_at due_on due_time is_visit note",
        goes_on_a_condition: "",
        stays: "action_id action_user_id assignee_id contact_id created_at deal_id deleted_at id property_id result_id updated_at workspace_id",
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
        stays: "consent_version created_at id intent is_active is_broker_site name public_key sites updated_at version workspace_id",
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
        stays: "actor_member_id contact_id deal_id emailed_on fields id kind member_id occurred_at previous_value property_id removed_user_ids seen_at workspace_id",
    },
    Decided {
        table: "ownership_requests",
        goes: "",
        goes_on_a_condition: "",
        stays: "answered_at answered_by_member_id contact_id created_at from_member_id id reason requested_by_member_id side status to_member_id workspace_id",
    },
    // Goes when nobody but who leaves wrote in it.
    Decided {
        table: "property_searches",
        goes: "",
        goes_on_a_condition: "bedrooms_from categories city city_key district_keys districts is_filled price_from_cents price_to_cents purpose state",
        stays: "contact_id has_other_author recorded_by_user_id updated_at version workspace_id",
    },
    // It speaks of another customer: it goes when that one goes too, and nobody but who leaves wrote in it.
    Decided {
        table: "referrals",
        goes: "",
        goes_on_a_condition: "invalid_reason invalidated_at note recorded_at",
        stays: "contact_id has_other_author recorded_by_user_id referrer_id version workspace_id",
    },
    Decided {
        table: "site_lead_notices",
        goes: "",
        goes_on_a_condition: "",
        stays: "last_sent_at waiting_since workspace_id",
    },
    Decided {
        table: "stages",
        goes: "funnel kind name",
        goes_on_a_condition: "",
        stays: "created_at deleted_at id name_key position simple_stage updated_at workspace_id",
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

/// What each reading of `contacts.anonymized_at` makes of a customer who left and was erased only by
/// the term of the original. How many lines name it in each file, and why they need not tell the two
/// apart: what does is `erased_on_request`.
const ERASED_READS: [(&str, usize, &str); 27] = [
    ("contacts.rs", 7, "hides, and who left is hidden anyway"),
    ("deals.rs", 1, "refuses a deal where everyone was erased"),
    (
        "departure_hold.rs",
        3,
        "who is held was not erased by the term",
    ),
    (
        "departure_package.rs",
        1,
        "without a package, and the term needs one",
    ),
    (
        "departure_package/arrival.rs",
        2,
        "erased in the account where they arrived, and never by the term; the name of who was erased there is gone",
    ),
    (
        "departure_package/referrals.rs",
        1,
        "both arrived, and the agency already erased its copy of one of them",
    ),
    (
        "departure_package/request.rs",
        1,
        "the agency has no copy to erase",
    ),
    (
        "departure_requests.rs",
        2,
        "who is leaving now; and without a package, and the term needs one",
    ),
    (
        "erasure.rs",
        4,
        "erases, nobody else is left in the deal, and the agency has no copy to protect",
    ),
    (
        "followed_deals.rs",
        1,
        "the captor is not told the name of the buyer",
    ),
    ("leads.rs", 1, "hides, and who left is hidden anyway"),
    (
        "postgres_activity_repository.rs",
        1,
        "hides the proposals of a deal where nobody is left",
    ),
    (
        "postgres_broker_request_repository.rs",
        3,
        "the agency has no copy to erase, and hides only the name of who waits in the two lists",
    ),
    (
        "postgres_contact_repository.rs",
        2,
        "shows the day to who still sees the record",
    ),
    (
        "postgres_departure_notice_repository.rs",
        2,
        "without a package, and the term needs one",
    ),
    (
        "postgres_departure_package_repository.rs",
        1,
        "without a package, and the term needs one",
    ),
    (
        "postgres_departure_record_repository.rs",
        2,
        "hides the name; and without a package, and the term needs one",
    ),
    (
        "postgres_departure_repository.rs",
        2,
        "who is leaving now, and erased_on_request",
    ),
    (
        "postgres_departure_request_repository.rs",
        4,
        "hides from the search, and the record that arrived",
    ),
    (
        "postgres_erasure_request_repository.rs",
        1,
        "a request of who is in the agency",
    ),
    (
        "postgres_lost_file_repository.rs",
        1,
        "the agency has no copy to go back to",
    ),
    (
        "postgres_original_term_repository.rs",
        3,
        "the agency has no copy to erase, and nobody is left in the deal",
    ),
    (
        "postgres_privacy_repository.rs",
        1,
        "hides another record of the person",
    ),
    (
        "postgres_property_arrival_repository.rs",
        2,
        "without a package, and the term needs one; and erased in the account where they arrived",
    ),
    (
        "postgres_property_copy_repository.rs",
        1,
        "the term erases nobody that a property names, so it was not the term",
    ),
    ("postgres_referral_repository.rs", 1, "hides the name"),
    ("record_access.rs", 2, "ends a conversation of the chat"),
];

#[test]
fn every_reading_of_an_erased_customer_was_classified() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/infra/database"));
    let mut folders = vec![root.to_path_buf()];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.strip_prefix(root).unwrap().to_str().unwrap();
            if name.contains("tests") || name == "departure_columns.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let lines = text.lines().take_while(|line| *line != "mod tests {");
            let reads = lines.filter(|line| line.contains("anonymized_at")).count();
            if reads > 0 {
                found.push((name.to_owned(), reads));
            }
        }
    }
    found.sort();
    let mut classified = ERASED_READS.map(|(file, reads, _)| (file.to_owned(), reads));
    classified.sort();
    assert_eq!(
        found, classified,
        "a new reading of anonymized_at: does it take something from another customer because this \
         one was erased by the term of the original? Then use erased_on_request. Classify it here"
    );
}
