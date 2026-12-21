use serde_json::{Map, Value, json};

const VISIBLE_CHARS: usize = 2;
const MIN_CHARS_TO_SHOW_ANY: usize = 6;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AuditChanges(Map<String, Value>);

impl AuditChanges {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn value(self, field: &str, value: impl Into<Value>) -> Self {
        self.with(field, value.into())
    }

    pub fn masked(self, field: &str, value: &str) -> Self {
        self.with(field, mask(value).into())
    }

    pub fn changed(self, field: &str) -> Self {
        self.with(field, json!({ "changed": true }))
    }

    fn with(mut self, field: &str, value: Value) -> Self {
        self.0.insert(field.to_string(), value);
        self
    }
}

impl From<AuditChanges> for Value {
    fn from(changes: AuditChanges) -> Self {
        Value::Object(changes.0)
    }
}

fn is_separator(character: char) -> bool {
    character.is_ascii_punctuation() || character.is_whitespace()
}

fn mask(value: &str) -> String {
    let total = value.chars().filter(|c| !is_separator(*c)).count();
    let hidden = if total < MIN_CHARS_TO_SHOW_ANY {
        total
    } else {
        total - VISIBLE_CHARS
    };
    let mut seen = 0;
    value
        .chars()
        .map(|character| {
            if is_separator(character) {
                return character;
            }
            seen += 1;
            if seen <= hidden { '•' } else { character }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_shows_at_most_the_last_two_characters() {
        for (value, expected) in [
            ("529.982.247-25", "•••.•••.•••-25"),
            ("12ABC34501DE35", "••••••••••••35"),
            ("ana@example.com", "•••@•••••••.•om"),
            ("12345-6", "••••5-6"),
            ("0001", "••••"),
            ("", ""),
        ] {
            assert_eq!(mask(value), expected);
        }
    }

    #[test]
    fn each_kind_of_field_is_recorded_its_own_way() {
        let changes = AuditChanges::new()
            .value("role", vec!["broker", "admin"])
            .masked("cpf", "52998224725")
            .changed("address");

        assert_eq!(
            Value::from(changes),
            json!({
                "role": ["broker", "admin"],
                "cpf": "•••••••••25",
                "address": { "changed": true }
            })
        );
    }
}
