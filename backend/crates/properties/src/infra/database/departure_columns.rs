use sqlx::PgPool;

use crate::test_support::migrated;

/// What the copy of a property that left with its broker does with each column. On a condition: a person only when
/// they are in the list of that departure, a file only when nobody who stays signed it or is in its rental, and the
/// details of the history and of the prices only when the broker wrote them.
/// Ids, versions, authors and dates of the record stay: the copy has its own.
struct Decided {
    table: &'static str,
    goes: &'static str,
    goes_on_a_condition: &'static str,
    stays: &'static str,
}

const fn stays(table: &'static str, stays: &'static str) -> Decided {
    Decided {
        table,
        goes: "",
        goes_on_a_condition: "",
        stays,
    }
}

const DECIDED: &[Decided] = &[
    stays(
        "arrivals",
        "arrived_at missing_files package_id property_id workspace_id",
    ),
    Decided {
        table: "authorization_events",
        goes: "fields kind occurred_at",
        goes_on_a_condition: "",
        stays: "authorization_id has_arrived id member_id workspace_id",
    },
    Decided {
        table: "authorization_signers",
        goes: "",
        goes_on_a_condition: "contact_id",
        stays: "authorization_id workspace_id",
    },
    Decided {
        table: "authorizations",
        goes: "ended_on ends_on exclusive_until fee_cents fee_percentage given_to is_exclusive purpose starts_on",
        goes_on_a_condition: "content_type file_name sent_at size_bytes storage_key",
        stays: "action_id anonymized_signers created_at id property_id registered_by_member_id version workspace_id",
    },
    stays("code_counters", "last_number workspace_id"),
    stays(
        "departure_package_files",
        "arrived_at details id kind of_id package_id sha256 size_bytes storage_key width workspace_id",
    ),
    stays(
        "departure_package_people",
        "contact_id of_id package_id role workspace_id",
    ),
    stays(
        "departure_package_rentals",
        "ended_on package_id rental_id workspace_id",
    ),
    stays(
        "departure_packages",
        "arrived_as arrived_at checked_at content departure_id erased_at id property_id workspace_id",
    ),
    stays(
        "departure_properties",
        "departure_id left_at original_erased_at property_id workspace_id",
    ),
    stays(
        "developers",
        "created_at id name name_key version workspace_id",
    ),
    stays(
        "development_history",
        "changed_at changed_by_member_id development_id floor_plan_id id kind price_list_id sections workspace_id",
    ),
    stays(
        "developments",
        "action_id catalog_version category city complement created_at deleted_at delivery_month description developer_id differentials district id name photos_version private_notes reference_points registered_by_member_id registration_number removed_by_member_id state street street_number updated_at version works workspace_id zip_code",
    ),
    Decided {
        table: "documents",
        goes: "content_type file_name kind size_bytes storage_key",
        goes_on_a_condition: "",
        stays: "created_at id property_id sent_by_member_id workspace_id",
    },
    stays(
        "floor_plans",
        "action_id added_by_member_id availability bathrooms bedrooms category checked_on created_at deleted_at development_id floors id name name_key parking_spaces photos_version private_area private_bathroom rooms suites total_area version workspace_id",
    ),
    Decided {
        table: "history",
        goes: "changed_at kind",
        goes_on_a_condition: "from_status sections to_status",
        stays: "changed_by_member_id has_arrived id property_id workspace_id",
    },
    Decided {
        table: "owners",
        goes: "",
        goes_on_a_condition: "contact_id",
        stays: "linked_at linked_by_member_id property_id workspace_id",
    },
    Decided {
        table: "photos",
        goes: "caption content_type file_id position sha256 size_bytes status version_heights version_widths versions_bytes",
        goes_on_a_condition: "",
        stays: "action_id attempts batch_id batch_place created_at development_id floor_plan_id id next_attempt_at property_id sent_by_member_id updated_at workspace_id",
    },
    Decided {
        table: "price_changes",
        goes: "changed_at kind",
        goes_on_a_condition: "from_cents to_cents",
        stays: "changed_by_member_id has_arrived id property_id workspace_id",
    },
    stays(
        "price_list_changes",
        "changed_at changed_by_member_id development_id floor_plan_id from_down_payment_cents from_ends_on from_installment_cents from_price_cents from_starts_on id price_list_id to_down_payment_cents to_ends_on to_installment_cents to_price_cents to_starts_on workspace_id",
    ),
    stays(
        "price_list_prices",
        "development_id down_payment_cents floor_plan_id installment_cents price_cents price_list_id workspace_id",
    ),
    stays(
        "price_lists",
        "action_id created_at development_id ends_on id saved_by_member_id starts_on workspace_id",
    ),
    Decided {
        table: "properties",
        goes: "accepts_exchange accepts_financing available_from bathrooms bedrooms block built_in category city complement condominium_fee_cents condominium_name description district floor floors furnished guarantees parking_spaces private_area private_bathroom property_tax_cents property_tax_period purpose reference_points registry_number rent_cents rooms sale_price_cents state status street street_number suites title title_is_manual total_area unit zip_code",
        goes_on_a_condition: "",
        stays: "action_id anonymized_at belongs_to captor_member_id code_number created_at deleted_at id leaving_since photos_version private_notes registered_by_member_id registry_number_hash removed_by_member_id search_text transferred_at updated_at version workspace_id",
    },
    Decided {
        table: "rental_adjustments",
        goes: "created_at new_rent_cents old_rent_cents percentage previous_adjustment_on starts_on undone_at",
        goes_on_a_condition: "",
        stays: "id rental_id workspace_id",
    },
    Decided {
        table: "rental_controls",
        goes: "charged_month condominium_fee first_month property_tax",
        goes_on_a_condition: "",
        stays: "created_at rental_id turned_on_by_member_id updated_at workspace_id",
    },
    Decided {
        table: "rental_events",
        goes: "adjustment_id ended_on ends_on fields kind occurred_at penalty_cents",
        goes_on_a_condition: "",
        stays: "has_arrived id member_id rental_id workspace_id",
    },
    Decided {
        table: "rental_files",
        goes: "",
        goes_on_a_condition: "content_type file_name kind size_bytes storage_key",
        stays: "created_at id rental_id sent_by_member_id workspace_id",
    },
    Decided {
        table: "rental_month_events",
        goes: "kind month new_condominium_fee_cents new_fee_cents new_property_tax_cents new_rent_cents occurred_at old_condominium_fee_cents old_fee_cents old_property_tax_cents old_rent_cents",
        goes_on_a_condition: "",
        stays: "action_id has_arrived id member_id rental_id workspace_id",
    },
    Decided {
        table: "rental_month_records",
        goes: "amount_cents happened_on kind late_charges_cents month reason removed_at",
        goes_on_a_condition: "contact_id",
        stays: "action_id created_at has_arrived id recorded_by_member_id removed_by_member_id rental_id workspace_id",
    },
    Decided {
        table: "rental_months",
        goes: "condominium_fee_cents contract_condominium_fee_cents contract_fee_cents contract_property_tax_cents contract_rent_cents due_on fee_cents is_dismissed month property_tax_cents rent_cents rent_receiver transfer_day",
        goes_on_a_condition: "",
        stays: "created_at rental_id version workspace_id",
    },
    Decided {
        table: "rental_parties",
        goes: "",
        goes_on_a_condition: "contact_id role",
        stays: "rental_id workspace_id",
    },
    Decided {
        table: "rentals",
        goes: "adjustment_index agreed_penalty_cents brokerage_cents condominium_fee_cents due_day ended_on ending_reason ends_on fee_base fee_cents fee_percentage guarantee guarantee_ends_on kind next_adjustment_on penalty_cents property_tax_cents rent_cents rent_receiver starts_on term_started_on transfer_day",
        goes_on_a_condition: "",
        stays: "action_id anonymized_parties created_at id is_renewal_dismissed property_id registered_by_member_id version workspace_id",
    },
    stays(
        "side_requests",
        "answered_at answered_by_member_id belongs_to captor_member_id created_at id property_id requested_by_member_id status workspace_id",
    ),
];

#[sqlx::test(migrations = false)]
async fn every_column_was_decided_for_the_copy_of_a_property_that_left(pool: PgPool) {
    migrated(&pool).await;
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, string_agg(column_name, ' ' ORDER BY column_name COLLATE \"C\") \
         FROM information_schema.columns \
         WHERE table_schema = 'properties' AND table_name <> '_sqlx_migrations' GROUP BY table_name \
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
        "a new table or column of properties: decide whether it goes with the broker who leaves"
    );
}
