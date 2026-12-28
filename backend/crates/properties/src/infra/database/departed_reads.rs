//! What each statement on a table of a property does with one that left an agency with its broker.

use std::path::Path;

/// Not found, by `transferred_at` or by `seen`.
const HIDES: &str = "does not find it";
/// Not found once the broker left, also while it waits: nobody writes it.
const REFUSES: &str = "refuses to write it, by leaving_since";
const HELD: &str = "in a transaction that already holds the property by a lock that refuses it";
const DESK: &str = "for who already found the property by PropertyDesk, which does not find it";
const LISTED: &str = "of ids that a list above already chose";
/// The data is still in the account: erasing, exporting, merging and keeping for 5 years reach it.
const REACHES: &str = "still reaches it, for the person whose data it has";
const FILES: &str = "still counts its files, or the clean-up would erase them";
/// Only the ones that left: nothing of it is in a route, a log or an answer.
const ARRIVES: &str = "writes in the account of the broker, and reads only the day it left";
const COPIES: &str = "is what copies it for who left";
const TERM: &str = "is what the term erases, once there is a checked copy";
const PREPARES: &str = "still finishes its photos";
const NEW: &str = "of a property that is born now";
const SITE: &str = "of the site of an individual account, which no broker leaves";
const OTHER: &str = "of a development, which does not leave";

/// The function, how many of its lines name one of the tables, and what they do.
type Decision = (&'static str, usize, &'static str);

const DECIDED: [(&str, &[Decision]); 37] = [
    (
        "matches.rs",
        &[("property_offer", 1, HIDES), ("found", 1, HIDES)],
    ),
    (
        "catalogue_epoch.rs",
        &[
            ("raise_replaced", 3, HELD),
            ("lock_offers", 2, HELD),
            ("raise_offers", 1, HELD),
        ],
    ),
    (
        "catalogue_gate.rs",
        &[("joined", 5, HIDES), ("SHOWN", 1, HIDES)],
    ),
    (
        "deal_copies.rs",
        &[
            ("deal_copy", 2, HIDES),
            ("named", 1, HIDES),
            ("hold_property", 1, REFUSES),
            ("property_owners", 1, HIDES),
            (
                "hold_property_owners",
                1,
                "waits for it, and then property_owners has nobody",
            ),
        ],
    ),
    (
        "ownership.rs",
        &[
            ("owns_any", 1, HIDES),
            ("is_named", 4, REACHES),
            ("list_owned", 2, REACHES),
            ("export_owned", 3, REACHES),
            (
                "list_named",
                4,
                "of a property that the caller saw or holds",
            ),
            ("linked_to", 7, REACHES),
            ("lock_linked", 1, REACHES),
            ("captors_naming", 1, HIDES),
            ("advance", 1, REACHES),
            ("move_owner", 2, REACHES),
            ("erase_owner", 2, REACHES),
            ("empty", 2, REACHES),
            ("erase_documents", 1, REACHES),
            ("erase_photos", 1, REACHES),
        ],
    ),
    (
        "ownership/arrival.rs",
        &[
            ("insert_property", 3, ARRIVES),
            ("insert_authorizations", 4, ARRIVES),
            ("insert_rentals", 1, ARRIVES),
            ("insert_papers", 3, ARRIVES),
            ("has_arrived", 1, ARRIVES),
            ("packed_photo", 1, ARRIVES),
            ("hold_photo_room", 1, ARRIVES),
        ],
    ),
    (
        "ownership/authorizations.rs",
        &[
            ("OWNED", 2, REACHES),
            ("GIVEN", 2, REACHES),
            ("export_given", 2, REACHES),
            ("list_kept_files", 3, REACHES),
            ("count_kept_photos", 1, REACHES),
            ("count_given", 2, REACHES),
            ("move_signer", 3, REACHES),
            ("erase_signer", 5, REACHES),
        ],
    ),
    (
        "ownership/copy.rs",
        &[
            ("WAITS", 1, COPIES),
            ("RENTAL_IN_FORCE", 1, COPIES),
            ("PEOPLE", 7, COPIES),
            ("MISSING_SIGNERS", 1, COPIES),
            ("IS_GIVEN", 1, COPIES),
            ("MISSING_PARTIES", 1, COPIES),
            ("has_lost_someone", 1, COPIES),
            ("list_to_copy", 1, COPIES),
            ("read_files", 6, COPIES),
            ("read_content", 6, COPIES),
            ("store_package", 3, COPIES),
            ("last_copies", 2, COPIES),
        ],
    ),
    (
        "ownership/package_erasure.rs",
        &[
            ("rentals_on_the_way", 7, COPIES),
            (
                "has_files_on_the_way",
                2,
                "reads the owners in the account of the broker",
            ),
        ],
    ),
    (
        "ownership/departure.rs",
        &[
            ("list_captured", 14, REFUSES),
            ("captor_leaves", 4, "is what makes it leave"),
            (
                "list_departed",
                3,
                "says only its code, on the page of the departure, and there the one it has in the new account",
            ),
            ("on_the_way", 1, "only counts, for the page of who left"),
            (
                "wait_for_who_left",
                1,
                "says to who left whether any did not arrive, and not which",
            ),
            (
                "lock_waiting",
                2,
                "locks the one a deal sells and the ones that wait",
            ),
            (
                "would_waiting_leave",
                1,
                "says whether one that waits would leave, and not which",
            ),
            ("waiting_leave", 2, "is what makes one that waits leave"),
            ("list_only_copies", 1, REACHES),
        ],
    ),
    (
        "ownership/lost.rs",
        &[
            (
                "files_of_property",
                1,
                "is of the command of the operation, which only shows ids",
            ),
            ("accept_losses", 1, "holds it for that command"),
        ],
    ),
    (
        "ownership/referrals.rs",
        &[
            ("export_received", 5, HIDES),
            ("export_sent", 2, HIDES),
            ("merge", 5, REACHES),
            ("erase", 5, REACHES),
        ],
    ),
    (
        "ownership/rentals.rs",
        &[
            ("MINE", 1, REACHES),
            ("RECEIVED", 1, REACHES),
            ("list_party_rentals", 3, REACHES),
            ("has_pending_money", 2, "of a removal, which refuses it"),
            ("list_pending_rentals", 4, REACHES),
            ("list_party_rental_files", 2, REACHES),
            ("export_party_rentals", 2, REACHES),
            ("export_rental_transfers", 3, REACHES),
            ("refuse_both_sides", 4, HIDES),
            ("move_party", 4, REACHES),
            ("erase_party", 4, REACHES),
        ],
    ),
    (
        "ownership/original_term.rs",
        &[
            ("due", 2, TERM),
            ("hold_original", 1, TERM),
            ("originals", 4, TERM),
            ("erase_original", 16, TERM),
            ("count_kept_originals", 5, "only how many, for the log"),
        ],
    ),
    (
        "postgres_ad_text_repository.rs",
        &[
            ("list", 1, HIDES),
            ("save", 1, HELD),
            ("remove", 1, HELD),
            ("hold", 1, HELD),
            ("is_same_source", 1, HELD),
            ("erase", 1, REACHES),
        ],
    ),
    (
        "postgres_authorization_repository.rs",
        &[
            ("SELECT", 2, DESK),
            ("hold_room", 1, HELD),
            ("check_signers", 1, HELD),
            ("check_purpose", 1, HELD),
            ("insert_signers", 1, HELD),
            ("record_event", 1, HELD),
            ("noticed", 1, HIDES),
            ("register", 1, HELD),
            ("save", 2, HELD),
            ("list_changes", 2, DESK),
        ],
    ),
    (
        "postgres_catalogue_desk_repository.rs",
        &[
            ("desk", 3, HIDES),
            ("COLUMNS", 1, HIDES),
            ("covers", 3, LISTED),
            ("lock_offer", 1, HELD),
            ("raise_version", 1, HELD),
            ("authorization_to_confirm", 1, HELD),
            ("write_audience", 4, HELD),
            ("add_readers", 1, HELD),
            ("insert_offer", 4, HELD),
            ("confirm_partners", 1, HELD),
            ("has_askers", 2, LISTED),
            ("of_codes", 1, HIDES),
            ("count_waiting", 2, SITE),
            ("confirm", 1, HELD),
            ("offers_made_by", 2, REACHES),
            ("open_access", 3, SITE),
            ("access_number", 3, SITE),
        ],
    ),
    (
        "postgres_catalogue_reader_repository.rs",
        &[
            ("photos_of", 3, LISTED),
            ("stored_photo", 2, HIDES),
            ("address", 1, HIDES),
        ],
    ),
    (
        "postgres_development_repository.rs",
        &[("DEVELOPMENT", 1, OTHER)],
    ),
    (
        "postgres_development_repository/floor_plans.rs",
        &[("read", 1, OTHER), ("erase_photos", 1, OTHER)],
    ),
    (
        "postgres_document_repository.rs",
        &[
            ("find_property", 1, HIDES),
            ("hold_room", 1, HELD),
            ("list", 1, DESK),
            ("register", 1, HELD),
            ("remove", 1, HELD),
            ("workspace_ids", 1, FILES),
            ("keys_in_use", 3, FILES),
        ],
    ),
    (
        "postgres_owner_repository.rs",
        &[
            ("is_referrer", 1, HELD),
            ("erase_referral_by", 1, HELD),
            ("owned", 2, HIDES),
            ("list_ids", 1, DESK),
            ("save", 2, HELD),
        ],
    ),
    (
        "postgres_photo_repository.rs",
        &[
            ("names", 1, "only the name of the table"),
            ("lock_owner_for_job", 1, PREPARES),
            ("read_version", 1, HIDES),
            ("write_order", 1, HELD),
            ("places", 1, HELD),
            ("hold_space", 2, "still counts the space that it takes"),
            ("hold_room", 2, HELD),
            ("album", 1, DESK),
            ("photos_waiting", 1, "still counts the space that it takes"),
            ("insert_photo", 1, HELD),
            ("covers", 1, HIDES),
            ("set_caption", 1, HELD),
            ("prepare_again", 1, HELD),
            ("remove", 1, HELD),
            ("take_next", 3, PREPARES),
            ("record_versions", 2, PREPARES),
            ("postpone", 1, PREPARES),
            ("record_failure", 1, PREPARES),
            ("used_bytes", 1, "still counts the space that it takes"),
            ("workspace_ids", 1, FILES),
            ("logo_versions", 1, FILES),
        ],
    ),
    (
        "postgres_photo_repository/logo.rs",
        &[("CARRY_THE_LOGO", 2, HIDES), ("take_behind", 1, HIDES)],
    ),
    (
        "postgres_property_repository.rs",
        &[
            ("HISTORY", 2, DESK),
            ("find_one", 1, HIDES),
            ("record_prices", 1, HELD),
            ("touch", 1, REFUSES),
            ("insert_event", 1, HELD),
            (
                "current_authorization",
                1,
                "of a property that seen already chose",
            ),
            ("repeated", 1, HIDES),
            ("all_repeated", 1, HIDES),
            ("filtered", 2, HIDES),
            ("register", 2, NEW),
            ("save", 1, REFUSES),
            ("change_captor", 1, HELD),
            ("list_removed", 1, HIDES),
            ("list_repeated", 1, HIDES),
            ("list_captured", 1, HIDES),
            ("list_captors", 1, HIDES),
            ("list_places", 1, HIDES),
            ("list_matches", 1, HIDES),
        ],
    ),
    (
        "postgres_referral_repository.rs",
        &[("referred", 2, HIDES), ("find", 2, DESK), ("save", 6, HELD)],
    ),
    (
        "postgres_registry_number_repository.rs",
        &[
            ("find", 1, HIDES),
            ("save", 1, HELD),
            ("list_matches", 1, HIDES),
        ],
    ),
    (
        "postgres_rental_file_repository.rs",
        &[
            ("hold_room", 2, HELD),
            ("list", 1, DESK),
            ("register", 1, HELD),
            ("remove", 1, HELD),
        ],
    ),
    (
        "postgres_rental_month_repository.rs",
        &[
            ("read_earlier", 1, DESK),
            ("read_ledger", 3, DESK),
            ("ACCOUNT_MONTHS", 2, LISTED),
            ("read_ledgers", 1, LISTED),
            ("was_done", 2, HELD),
            ("is_removed", 1, HELD),
            ("save_month", 1, HELD),
            ("insert_record", 1, HELD),
            ("insert_event", 1, HELD),
            ("remove_record", 1, HELD),
            ("move_due_dates", 1, HELD),
            ("list_ledgers", 1, HIDES),
            ("list_receipts", 1, LISTED),
            ("save_control", 2, HELD),
            ("change_month", 1, HELD),
            ("list_changes", 4, DESK),
        ],
    ),
    (
        "postgres_rental_repository.rs",
        &[
            ("erase_months", 4, HELD),
            ("lock_property", 1, REFUSES),
            ("lock_property_of_a_mistake", 1, REFUSES),
            (
                "has_rental_in_force",
                1,
                "for who found the property or holds it",
            ),
            ("has_landlord_in_force", 1, HELD),
            ("move_property", 1, HELD),
            ("check_landlords", 1, HELD),
            ("select", 6, HIDES),
            ("read", 1, LISTED),
            ("insert_parties", 1, HELD),
            ("save_adjustment", 2, HELD),
            ("save_charges", 2, HELD),
            ("record_event", 1, HELD),
            ("list", 1, DESK),
            ("is_free", 2, DESK),
            ("register", 1, HELD),
            ("save", 3, HELD),
            ("remove", 2, HELD),
            ("list_changes", 3, DESK),
            ("list_of_contact", 2, HIDES),
        ],
    ),
    (
        "postgres_side_request_repository.rs",
        &[
            (
                "FROM",
                1,
                "by id after PropertyDesk, and by seen in the list",
            ),
            ("owners_of", 1, HELD),
            ("accept", 1, HELD),
        ],
    ),
    (
        "postgres_site_listing_repository.rs",
        &[
            ("photos_of", 1, LISTED),
            ("PANEL", 3, HIDES),
            ("covers", 3, LISTED),
            ("lock_listings", 1, SITE),
            ("held", 1, HELD),
            ("same_source", 1, HELD),
            ("write_photos", 3, HELD),
            (
                "account_of_photo",
                1,
                "says only the account, and shown_photo hides it",
            ),
            ("keyed_photos", 2, HIDES),
            ("shown_photo", 2, HIDES),
            ("draft", 2, LISTED),
            ("write_copy", 4, HELD),
            ("take_off", 1, HELD),
            ("highlight", 2, SITE),
        ],
    ),
    (
        "property_row.rs",
        &[("columns", 2, "of a property that the query already chose")],
    ),
    (
        "rental_fees.rs",
        &[
            (
                "rental_fees",
                5,
                "for the finance of an individual account, which no broker leaves",
            ),
            ("publish", 2, HELD),
            ("publish_new", 2, HELD),
        ],
    ),
    (
        "site_listing_copy.rs",
        &[
            ("refresh", 2, HELD),
            ("erase", 2, HELD),
            ("remove", 3, HELD),
            ("close_offers", 1, HELD),
            ("is_offered", 1, HELD),
            ("name_offer_photos", 3, HELD),
            ("photo_order", 2, HELD),
            ("touch", 1, HELD),
        ],
    ),
    (
        "site_listing_gate.rs",
        &[("joined", 3, HIDES), ("purpose", 1, HIDES)],
    ),
    (
        "write_door.rs",
        &[
            ("lock_property", 1, REFUSES),
            (
                "refuse_own_properties",
                1,
                "of who is still in the agency, and theirs did not leave",
            ),
        ],
    ),
];

const TABLES: [&str; 19] = [
    "properties",
    "owners",
    "referrals",
    "photos",
    "documents",
    "authorizations",
    "authorization_signers",
    "authorization_events",
    "rentals",
    "history",
    "price_changes",
    "departure_properties",
    "site_listings",
    "site_listing_photos",
    "ad_texts",
    "catalogue_offers",
    "catalogue_audiences",
    "catalogue_accesses",
    "catalogue_offer_photos",
];

fn first_word(text: &str) -> &str {
    text.split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
        .next()
        .unwrap()
}

fn names_a_table(line: &str) -> bool {
    line.match_indices("properties.").any(|(at, schema)| {
        let table = first_word(&line[at + schema.len()..]);
        // A field of `in_properties`, for instance, is not of the schema.
        let is_schema =
            !line[..at].ends_with(|letter: char| letter.is_alphanumeric() || letter == '_');
        is_schema && (TABLES.contains(&table) || table.starts_with("rental_"))
    })
}

/// Each file of `root` that is not of a test, with its path from there.
fn sources(root: &Path) -> Vec<(String, String)> {
    let mut folders = vec![root.to_path_buf()];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let file = path.strip_prefix(root).unwrap().to_str().unwrap();
            if file.contains("tests") || file == "departed_reads.rs" {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else if file.ends_with(".rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                let code = text.lines().take_while(|line| *line != "mod tests {");
                found.push((file.to_owned(), code.collect::<Vec<_>>().join("\n")));
            }
        }
    }
    found
}

#[test]
fn every_statement_on_a_table_of_a_property_was_decided_for_one_that_left() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/src/infra/database");
    let mut found = Vec::new();
    for (file, text) in sources(Path::new(root)) {
        let mut name = String::new();
        for line in text.lines() {
            if let Some((_, rest)) = line.split_once("fn ") {
                name = first_word(rest).to_owned();
            } else if (line.starts_with("const ") || line.starts_with("pub"))
                && let Some((_, rest)) = line.split_once("const ")
            {
                name = first_word(rest).to_owned();
            }
            if names_a_table(line) {
                match found.last_mut() {
                    Some((of, last, lines)) if *of == file && *last == name => *lines += 1,
                    _ => found.push((file.clone(), name.clone(), 1)),
                }
            }
        }
    }
    found.sort();
    let decided = DECIDED.iter().flat_map(|(file, functions)| {
        let line = |(name, lines, _): &Decision| (file.to_string(), name.to_string(), *lines);
        functions.iter().map(line)
    });
    let mut decided: Vec<_> = decided.collect();
    decided.sort();
    assert_eq!(
        found, decided,
        "decide what it does with a property that left an agency with its broker, and say it here"
    );
}

/// The decisions above are all of them only while nobody else reads these tables.
#[test]
fn only_this_folder_has_statements_on_the_tables_of_a_property() {
    let backend = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut files = 0;
    for folder in ["app/src", "crates"] {
        for (file, text) in sources(&backend.join(folder)) {
            files += 1;
            let is_decided = file.starts_with("properties/src/infra/database/");
            let line = text.lines().find(|line| names_a_table(line));
            if let Some(line) = line.filter(|_| !is_decided) {
                panic!("{folder}/{file} reads a property without a decision: {line}");
            }
        }
    }
    assert!(files > 500, "{files}");
}
