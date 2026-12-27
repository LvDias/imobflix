use std::path::Path;

const RAISES: &str = "raises the number";
/// With the offer closed in the same transaction, there is no number left.
const CLOSES: &str = "closes the offer";
const NEW: &str = "is of a property that is born now and was never offered";
const OTHER: &str = "writes no part of the address";
const SIGNERS: &str = "only says who gave the same authorization, with the same file";

const DECIDED: [(&str, &str, &str); 22] = [
    ("ownership.rs", "advance", OTHER),
    ("ownership.rs", "empty", CLOSES),
    ("ownership.rs", "erase_owner", RAISES),
    ("ownership.rs", "move_owner", RAISES),
    ("ownership/arrival.rs", "arrives", NEW),
    ("ownership/arrival.rs", "insert_papers", NEW),
    ("ownership/arrival.rs", "insert_property", NEW),
    ("ownership/authorizations.rs", "erase_signer", RAISES),
    ("ownership/authorizations.rs", "move_signer", SIGNERS),
    ("ownership/departure.rs", "captor_leaves", OTHER),
    ("ownership/departure.rs", "waiting_leave", OTHER),
    ("ownership/original_term.rs", "erase_original", CLOSES),
    ("postgres_authorization_repository.rs", "register", RAISES),
    ("postgres_authorization_repository.rs", "save", RAISES),
    ("postgres_owner_repository.rs", "save", RAISES),
    ("postgres_property_repository.rs", "change_captor", OTHER),
    ("postgres_property_repository.rs", "register", NEW),
    ("postgres_property_repository.rs", "save", RAISES),
    ("postgres_property_repository.rs", "touch", OTHER),
    ("postgres_registry_number_repository.rs", "save", OTHER),
    ("postgres_rental_repository.rs", "move_property", OTHER),
    ("postgres_side_request_repository.rs", "accept", OTHER),
];

/// The names that no `OTHER` may have.
const ADDRESS: [&str; 10] = [
    "DATA_COLUMNS",
    "condominium_name",
    "zip_code",
    "street",
    "complement",
    "block",
    "unit",
    "floor",
    "city",
    "district",
];

/// A name put together while running counts as any of them.
fn writes(body: &str) -> bool {
    let verbs = ["INSERT INTO ", "UPDATE ", "DELETE FROM "];
    verbs.iter().any(|verb| {
        let write = format!("{verb}properties.");
        let mut rests = body.split(&write).skip(1);
        rests.any(|rest| {
            let mut words = rest.split(|one: char| !one.is_ascii_alphanumeric() && one != '_');
            let table = words.next().unwrap_or_default();
            rest.starts_with('{') || ["owners", "authorizations", "properties"].contains(&table)
        })
    })
}

/// The file, the name and the body of each function that is not of a test.
fn functions(root: &Path) -> Vec<(String, String, String)> {
    let mut folders = vec![root.to_path_buf()];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let file = path.strip_prefix(root).unwrap().to_str().unwrap();
            if file.contains("tests") {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let (mut name, mut body) = (String::new(), String::new());
            let text = std::fs::read_to_string(&path).unwrap();
            for line in text.lines().take_while(|line| *line != "mod tests {") {
                if let Some((_, rest)) = line.split_once("fn ") {
                    let next = rest.split(['(', '<']).next().unwrap_or_default();
                    found.push((file.to_owned(), name, std::mem::take(&mut body)));
                    name = next.to_owned();
                }
                body.push_str(line);
                body.push('\n');
            }
            found.push((file.to_owned(), name, body));
        }
    }
    found
}

/// One forgotten would go on opening an address after the owner, or what the owner signed, is another.
#[test]
fn every_write_of_an_owner_an_authorization_or_an_address_was_decided() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/src/infra/database");
    let mut found = functions(Path::new(root));
    found.retain(|(_, _, body)| writes(body));
    found.sort();
    let names = found
        .iter()
        .map(|(file, name, _)| (file.as_str(), name.as_str()));
    let decided = DECIDED.map(|(file, name, _)| (file, name));
    assert_eq!(
        names.collect::<Vec<_>>(),
        decided,
        "decide what it does to who has the address of an offer released, and say it here"
    );
    for ((file, name, body), (_, _, decision)) in found.iter().zip(DECIDED) {
        let is_true = match decision {
            RAISES => body.contains("catalogue_epoch::raise"),
            CLOSES => body.contains("site_listing_copy::erase(") || body.contains("empty(conn"),
            OTHER => !ADDRESS.iter().any(|column| body.contains(column)),
            _ => true,
        };
        assert!(is_true, "{file}: {name} no longer {decision}");
    }
}
