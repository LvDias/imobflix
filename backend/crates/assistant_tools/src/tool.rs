use std::ops::RangeInclusive;

use serde_json::{Map, Value, json};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::answer::without_numbers;
use crate::{RecordIds, hide_numbers};

pub const PER_PAGE: &str = "20";
const TEXT_LIMIT: usize = 200;

#[derive(Clone, Copy)]
pub enum Field {
    Id(&'static str, &'static str),
    RequiredId(&'static str, &'static str),
    Text(&'static str, &'static str),
    Choice(&'static str, &'static [&'static str], &'static str),
    Flag(&'static str, &'static str),
    Year,
    RequiredYear,
    Month,
    RequiredMonth,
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
            Field::Year | Field::RequiredYear => "year",
            Field::Month | Field::RequiredMonth => "month",
            Field::Page => "page",
        }
    }

    fn is_required(self) -> bool {
        matches!(
            self,
            Field::RequiredId(..) | Field::RequiredYear | Field::RequiredMonth
        )
    }

    fn range(self) -> RangeInclusive<u64> {
        match self {
            Field::Year | Field::RequiredYear => 1900..=2199,
            Field::Month | Field::RequiredMonth => 1..=12,
            _ => 1..=1_000,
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
            number => json!({
                "type": "integer",
                "minimum": number.range().start(),
                "maximum": number.range().end(),
                "description": match number {
                    Field::Page => "Página da lista, com 20 itens cada. Começa em 1.",
                    Field::Month | Field::RequiredMonth => "Mês, de 1 a 12.",
                    _ => "Ano, com quatro dígitos.",
                },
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
            number => value
                .as_u64()
                .filter(|value| number.range().contains(value))
                .map(|value| value.to_string()),
        };
        read.ok_or_else(|| UseCaseError::validation(self.name(), "Valor inválido."))
    }
}

#[derive(Clone)]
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
            .filter(|field| field.is_required())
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
                None if field.is_required() => {
                    return Err(UseCaseError::validation(name, "Informe este campo."));
                }
                None => {}
            }
        }
        Ok(ToolRequest { path, query })
    }

    pub fn is_finance(&self) -> bool {
        self.path.starts_with("/api/finance/")
    }

    /// The records asked for and the ones in the answer, which is `Value::Null` when it failed.
    pub fn record_ids(&self, input: &Value, answer: &Value) -> RecordIds {
        let mut ids = RecordIds::default();
        let of_the_path = match self.path.split('/').nth(2) {
            Some("contacts") => "contact",
            Some("deals") => "deal",
            _ => "",
        };
        ids.collect(of_the_path, input);
        ids.collect("", answer);
        ids
    }

    pub fn answer(&self, input: &Value, body: &Value) -> Value {
        let mut answer = without_numbers((self.cut)(body));
        if let (Some(link), Some(place)) = (answer["link"].as_str(), screen_of(input)) {
            answer["link"] = json!(format!("{link}?{place}"));
        }
        answer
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

/// The address of the finance screens with the same book, period and filters.
fn screen_of(input: &Value) -> Option<String> {
    let book = Uuid::parse_str(input["book_id"].as_str()?).ok()?;
    let period = match (input["year"].as_u64(), input["month"].as_u64()) {
        (Some(year), Some(month)) => format!("&ano={year}&mes={month}"),
        (Some(year), None) => format!("&ano={year}&mes=todos"),
        (None, _) => String::new(),
    };
    let slug = |field: &str| {
        Some(match input[field].as_str()? {
            "income" => "&grupo=receita",
            "expense" => "&grupo=gasto",
            "investment" => "&grupo=investimento",
            "redemption" => "&grupo=resgate",
            "contribution" => "&grupo=aporte",
            "withdrawal" => "&grupo=retirada",
            "settled" => "&situacao=efetivado",
            "pending" => "&situacao=aguardando",
            "cancelled" => "&situacao=cancelado",
            "counted" => "&situacao=contados",
            _ => return None,
        })
    };
    let filters = [slug("group"), slug("status")].into_iter().flatten();
    let filters: String = filters.collect();
    let category = input["category"].as_str();
    let category = category.and_then(|id| Uuid::parse_str(id).ok());
    let category = category.map_or_else(String::new, |id| format!("&categoria={id}"));
    let text = input["text"].as_str();
    let text = text.map_or_else(String::new, |text| format!("&busca={}", encoded(text)));
    Some(format!("livro={book}{period}{filters}{category}{text}"))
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
