use serde_json::{Map, Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::answer::without_numbers;
use crate::hide_numbers;

pub const PER_PAGE: &str = "20";
const TEXT_LIMIT: usize = 200;
const LAST_PAGE: u64 = 1_000;

#[derive(Clone, Copy)]
pub enum Field {
    Id(&'static str, &'static str),
    RequiredId(&'static str, &'static str),
    Text(&'static str, &'static str),
    Choice(&'static str, &'static [&'static str], &'static str),
    Flag(&'static str, &'static str),
    Page,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Id(name, _)
            | Field::RequiredId(name, _)
            | Field::Text(name, _)
            | Field::Choice(name, _, _)
            | Field::Flag(name, _) => name,
            Field::Page => "page",
        }
    }

    fn schema(self) -> Value {
        match self {
            Field::Id(_, description) | Field::RequiredId(_, description) => {
                json!({ "type": "string", "format": "uuid", "description": description })
            }
            Field::Text(_, description) => {
                json!({ "type": "string", "maxLength": TEXT_LIMIT, "description": description })
            }
            Field::Choice(_, options, description) => {
                json!({ "type": "string", "enum": options, "description": description })
            }
            Field::Flag(_, description) => {
                json!({ "type": "boolean", "description": description })
            }
            Field::Page => json!({
                "type": "integer", "minimum": 1, "maximum": LAST_PAGE,
                "description": "Página da lista, com 20 itens cada. Começa em 1.",
            }),
        }
    }

    fn read(self, value: &Value) -> Result<String, UseCaseError> {
        let read = match self {
            Field::Id(..) | Field::RequiredId(..) => value
                .as_str()
                .and_then(|id| Uuid::parse_str(id).ok())
                .map(|id| id.to_string()),
            Field::Text(..) => {
                let text = value.as_str().filter(|text| {
                    text.chars().count() <= TEXT_LIMIT && !text.contains(char::is_control)
                });
                if text.is_some_and(|text| hide_numbers(text) != text) {
                    return Err(UseCaseError::validation(
                        self.name(),
                        "O chat não procura por CPF nem CNPJ. Procure pelo nome ou na tela.",
                    ));
                }
                text.map(str::to_string)
            }
            Field::Choice(_, options, _) => value
                .as_str()
                .filter(|option| options.contains(option))
                .map(str::to_string),
            Field::Flag(..) => value.as_bool().map(|flag| flag.to_string()),
            Field::Page => value
                .as_u64()
                .filter(|page| (1..=LAST_PAGE).contains(page))
                .map(|page| page.to_string()),
        };
        read.ok_or_else(|| UseCaseError::validation(self.name(), "Valor inválido."))
    }
}

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub permission: &'static str,
    pub reads_only: bool,
    pub method: &'static str,
    pub path: &'static str,
    pub(crate) fixed: &'static [(&'static str, &'static str)],
    pub(crate) fields: &'static [Field],
    pub(crate) cut: fn(&Value) -> Value,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ToolRequest {
    pub path: String,
    pub query: Vec<(&'static str, String)>,
}

impl Tool {
    pub fn input_schema(&self) -> Value {
        let properties: Map<String, Value> = self
            .fields
            .iter()
            .map(|field| (field.name().to_string(), field.schema()))
            .collect();
        let required: Vec<&str> = self
            .fields
            .iter()
            .filter(|field| matches!(field, Field::RequiredId(..)))
            .map(|field| field.name())
            .collect();
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        })
    }

    pub fn request(&self, input: &Value) -> Result<ToolRequest, UseCaseError> {
        let input = input
            .as_object()
            .ok_or_else(|| UseCaseError::validation("input", "Valor inválido."))?;
        if let Some(unknown) = input.keys().find(|name| {
            self.fields
                .iter()
                .all(|field| field.name() != name.as_str())
        }) {
            return Err(UseCaseError::validation(unknown, "Este campo não existe."));
        }
        let mut path = self.path.to_string();
        let mut query: Vec<_> = self
            .fixed
            .iter()
            .map(|(name, value)| (*name, value.to_string()))
            .collect();
        for field in self.fields {
            let name = field.name();
            let place = format!("{{{name}}}");
            match input.get(name).filter(|value| !value.is_null()) {
                Some(value) if path.contains(&place) => {
                    path = path.replace(&place, &field.read(value)?);
                }
                Some(value) => query.push((name, field.read(value)?)),
                None if matches!(field, Field::RequiredId(..)) => {
                    return Err(UseCaseError::validation(name, "Informe este campo."));
                }
                None => {}
            }
        }
        Ok(ToolRequest { path, query })
    }

    pub fn answer(&self, body: &Value) -> Value {
        without_numbers((self.cut)(body))
    }
}

impl ToolRequest {
    pub fn uri(&self) -> String {
        let query: Vec<String> = self
            .query
            .iter()
            .map(|(name, value)| format!("{name}={}", encoded(value)))
            .collect();
        match query.is_empty() {
            true => self.path.clone(),
            false => format!("{}?{}", self.path, query.join("&")),
        }
    }
}

fn encoded(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            byte => format!("%{byte:02X}"),
        })
        .collect()
}
