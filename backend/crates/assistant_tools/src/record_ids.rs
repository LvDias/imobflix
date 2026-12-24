use std::collections::BTreeSet;

use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordIds {
    pub contacts: BTreeSet<Uuid>,
    pub deals: BTreeSet<Uuid>,
    pub books: BTreeSet<Uuid>,
}

impl RecordIds {
    /// `name` is the field that holds this value: its `id` is one of a customer, a deal or a book
    /// only by that name.
    pub(crate) fn collect(&mut self, name: &str, value: &Value) {
        match value {
            Value::Array(values) => {
                for value in values {
                    self.collect(name, value);
                }
            }
            Value::Object(fields) => {
                for (field, value) in fields {
                    let field = if field == "id" { name } else { field };
                    self.collect(field, value);
                }
            }
            Value::String(id) => {
                let found = match name {
                    "contact" | "contacts" | "contact_id" => &mut self.contacts,
                    "deal" | "deals" | "deal_id" => &mut self.deals,
                    "book" | "books" | "book_id" => &mut self.books,
                    _ => return,
                };
                found.extend(Uuid::parse_str(id).ok());
            }
            _ => {}
        }
    }
}
