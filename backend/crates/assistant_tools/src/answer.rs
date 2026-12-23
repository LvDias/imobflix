use serde_json::{Map, Value, json};

use crate::hide_numbers;

const EXACT_FIELDS: [&str; 3] = ["id", "link", "whatsapp"];

pub fn pick(record: &Value, fields: &[&str]) -> Map<String, Value> {
    fields
        .iter()
        .filter_map(|field| {
            let value = record.get(field).filter(|value| !value.is_null())?;
            Some((field.to_string(), value.clone()))
        })
        .collect()
}

pub fn rows(body: &Value, cut: impl Fn(&Value) -> Map<String, Value>) -> Value {
    let rows = body["data"].as_array().into_iter().flatten();
    rows.map(|row| Value::Object(cut(row))).collect()
}

pub fn keeping(body: &Value, keep: impl Fn(&Value) -> bool) -> Value {
    let rows = body["data"].as_array().into_iter().flatten();
    json!({ "data": rows.filter(|row| keep(row)).collect::<Vec<_>>() })
}

pub fn names(records: &Value) -> Value {
    let records = records.as_array().into_iter().flatten();
    records.map(|record| record["name"].clone()).collect()
}

pub fn page(body: &Value) -> Value {
    let number = |field: &str| body["meta"][field].as_u64().unwrap_or_default();
    json!({
        "page": number("page"),
        "total": number("total"),
        "has_more": number("page") * number("per_page") < number("total"),
    })
}

pub fn not_in_the_chat(link: &str) -> Value {
    json!({ "notice": "Isto não aparece no chat. Veja na tela.", "link": link })
}

pub fn without_numbers(value: Value) -> Value {
    match value {
        Value::String(text) => Value::String(hide_numbers(&text)),
        Value::Array(values) => values.into_iter().map(without_numbers).collect(),
        Value::Object(fields) => fields
            .into_iter()
            .map(|(name, value)| {
                let is_exact = EXACT_FIELDS.contains(&name.as_str()) || name.ends_with("_id");
                let value = if is_exact {
                    value
                } else {
                    without_numbers(value)
                };
                (name, value)
            })
            .collect(),
        value => value,
    }
}
