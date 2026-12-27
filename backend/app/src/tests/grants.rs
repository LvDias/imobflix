//! `grants.sql` against every column that the code updates. Only an end-to-end test noticed one that was missing.

use std::path::{Path, PathBuf};

use super::*;

/// What the code only names at run time. A list of columns built there needs the whole table, and is not here.
const BUILT: [(&str, &[&str]); 3] = [
    (
        "{table}",
        &[
            "properties.properties",
            "properties.developments",
            "properties.floor_plans",
        ],
    ),
    (
        "finance.{}",
        &[
            "finance.categories",
            "finance.subcategories",
            "finance.accounts",
            "finance.cards",
            "finance.loans",
            "finance.card_debts",
            "finance.assets",
        ],
    ),
    ("{column}", &["told_at", "reviewed_at"]),
];

fn real(name: &str) -> Vec<&str> {
    let built = BUILT.iter().find(|(built, _)| *built == name);
    built.map_or(vec![name], |(_, names)| names.to_vec())
}

pub(super) fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if name.starts_with("test") || name.ends_with("_tests.rs") {
            continue;
        }
        if path.is_dir() {
            sources(&path, found);
        } else if name.ends_with(".rs") {
            found.push(path);
        }
    }
}

/// The columns of what comes after SET, up to the end of its list.
fn columns(set: &str) -> Vec<&str> {
    let mut depth = 0;
    let mut start = 0;
    let mut parts = Vec::new();
    let mut end = set.len();
    for (at, one) in set.char_indices() {
        let is_over = [" WHERE ", " FROM ", " RETURNING "]
            .iter()
            .any(|word| set[at..].starts_with(word));
        match one {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&set[start..at]);
                start = at + 1;
            }
            _ if one == '"' || one == ')' || (depth == 0 && is_over) => {
                end = at;
                break;
            }
            _ => {}
        }
    }
    parts.push(&set[start..end]);
    let names = parts.iter().map(|part| part.split('=').next().unwrap());
    names.map(str::trim).collect()
}

/// Each table and column of an UPDATE, also the one of ON CONFLICT.
fn updated(code: &str) -> Vec<(String, String)> {
    let code = code.split("\nmod tests {").next().unwrap();
    let words = code.replace("\\\n", " ");
    let code = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut found = Vec::new();
    for (at, update) in code.match_indices("UPDATE ") {
        let rest = &code[at + update.len()..];
        let (table, set) = if let Some(set) = rest.strip_prefix("SET ") {
            (code[..at].rsplit_once("INSERT INTO ").unwrap().1, set)
        } else {
            match rest.split_once(" SET ") {
                // The table and its alias. Anything longer is a FOR UPDATE.
                Some((table, set)) if !table.contains('"') && table.split(' ').count() <= 3 => {
                    (table, set)
                }
                _ => continue,
            }
        };
        for table in real(table.split(' ').next().unwrap()) {
            for column in columns(set).into_iter().flat_map(real) {
                found.push((table.to_owned(), column.to_owned()));
            }
        }
    }
    found
}

/// The role may delete a notice since the old ones go by time, and nothing else may.
#[test]
fn only_the_routine_of_the_old_notices_deletes_one() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("crates");
    let mut files = Vec::new();
    sources(&crates.join("customers/src"), &mut files);
    let deleting = files.iter().flat_map(|path| {
        let code = std::fs::read_to_string(path).unwrap().replace("\\\n", " ");
        let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
        let times = code.matches("DELETE FROM customers.owner_notices").count();
        vec![path.file_name().unwrap().to_owned(); times]
    });
    assert_eq!(
        deleting.collect::<Vec<_>>(),
        ["postgres_owner_notice_repository.rs"]
    );
}

async fn refused(pool: &PgPool, updated: &[(String, String)]) -> Vec<String> {
    let (tables, columns): (Vec<_>, Vec<_>) = updated.iter().cloned().unzip();
    sqlx::query_scalar(
        "SELECT DISTINCT one.name || ' ' || one.set FROM unnest($1::text[], $2::text[]) AS one (name, set) \
         WHERE NOT CASE WHEN one.set LIKE '%{%' THEN has_table_privilege('imobflix_app', one.name, 'UPDATE') \
         ELSE has_column_privilege('imobflix_app', one.name, one.set, 'UPDATE') END",
    )
    .bind(tables)
    .bind(columns)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_app_role_may_write_every_column_that_the_code_updates(pool: PgPool) {
    app_role_pool(&pool).await.close().await;
    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    sources(&backend.join("app/src"), &mut files);
    for entry in std::fs::read_dir(backend.join("crates")).unwrap() {
        sources(&entry.unwrap().path().join("src"), &mut files);
    }
    let code = files
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap());
    let updated: Vec<_> = code.flat_map(|code| updated(&code)).collect();
    assert_eq!(refused(&pool, &updated).await, Vec::<String>::new());

    // The one that was missing.
    sqlx::query("REVOKE UPDATE (details) ON properties.departure_package_files FROM imobflix_app")
        .execute(&pool)
        .await
        .unwrap();
    let missing = ["properties.departure_package_files details"];
    assert_eq!(refused(&pool, &updated).await, missing);
}
