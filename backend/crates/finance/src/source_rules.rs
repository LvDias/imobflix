use std::fs;
use std::path::{Path, PathBuf};

fn sources(folder: &Path) -> Vec<(PathBuf, String)> {
    fs::read_dir(folder)
        .unwrap()
        .flat_map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path)
            } else {
                let text = fs::read_to_string(&path).unwrap();
                vec![(path, text)]
            }
        })
        .collect()
}

fn files_with(words: &[&str]) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found: Vec<String> = ["src", "migrations"]
        .iter()
        .flat_map(|folder| sources(&root.join(folder)))
        .filter(|(_, text)| {
            let text = text.to_lowercase();
            words.iter().any(|word| text.contains(&word.to_lowercase()))
        })
        .map(|(path, _)| path.strip_prefix(root).unwrap().display().to_string())
        .filter(|path| path != "src/source_rules.rs")
        .collect();
    found.sort();
    found
}

#[test]
fn money_and_rates_never_touch_floating_point() {
    let words = ["f32", "f64", "::real", "double precision", "float"];
    assert_eq!(files_with(&words), Vec::<String>::new());
    let mut columns = files_with(&[" real"]);
    columns.retain(|path| path.starts_with("migrations/"));
    assert_eq!(columns, Vec::<String>::new());
}

#[test]
fn audit_entries_are_built_in_one_place_that_adds_the_finance_prefix() {
    let words = ["AuditEntry", "AUDIT_RECORDED", "audit.recorded"];
    assert_eq!(files_with(&words), ["src/application/audit.rs"]);
}
