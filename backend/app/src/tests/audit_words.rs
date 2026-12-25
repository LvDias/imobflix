use std::path::Path;

use super::grants::sources;

const ON_SCREEN: &str = include_str!("../../../../frontend/features/audit/components/format.ts");

/// The records that the code names by itself. Not the ones it chooses between, as the photos of a
/// property and of a development.
fn written(code: &str) -> Vec<String> {
    let code = code.split("#[cfg(test)]\nmod ").next().unwrap();
    let entries = code.split("AuditEntry::new(").skip(1).filter_map(|call| {
        let entity = call.splitn(3, ',').nth(2)?.trim_start();
        entity.strip_prefix('"')?.split('"').next()
    });
    let named = code.split("let entity = \"").skip(1);
    let named = named.filter_map(|rest| rest.split('"').next());
    let finance = code.split("text_enum!(FinanceEntity {").nth(1);
    let finance = finance.and_then(|list| list.split('}').next());
    let finance = finance.unwrap_or_default().split('"').skip(1).step_by(2);
    entries
        .chain(named)
        .map(String::from)
        .chain(finance.map(|name| format!("finance.{name}")))
        .collect()
}

#[test]
fn the_screen_has_a_word_for_every_record_that_the_server_writes() {
    let words = ON_SCREEN.split("const entityLabels").nth(1).unwrap();
    let words = words.split("\n};").next().unwrap();
    let has_word = |entity: &String| {
        let mut names = words.lines().filter_map(|line| line.split_once(": "));
        names.any(|(name, _)| name.trim().trim_matches('"') == entity.as_str())
    };

    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for folder in ["app/src", "crates"] {
        sources(&backend.join(folder), &mut files);
    }
    let code = files
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap());
    let written: Vec<_> = code.flat_map(|code| written(&code)).collect();
    // Each way of naming one is still found.
    for entity in ["contact", "departed_customer_search", "finance.book"] {
        assert!(written.iter().any(|found| found == entity), "{entity}");
    }
    let missing: Vec<_> = written.iter().filter(|entity| !has_word(entity)).collect();
    assert_eq!(missing, Vec::<&String>::new());
}
