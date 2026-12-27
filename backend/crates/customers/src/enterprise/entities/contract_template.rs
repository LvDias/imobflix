use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::{TemplateKind, text};

pub const MAX_TEMPLATES: usize = 50;
const MAX_NAME: usize = 80;
const MAX_TEXT: usize = 30_000;

#[derive(Clone, PartialEq, Eq)]
pub struct ContractTemplate {
    id: Uuid,
    name: String,
    kind: TemplateKind,
    text: String,
    version: i64,
}

impl ContractTemplate {
    pub fn new(name: String, kind: TemplateKind, text: String) -> Result<Self, UseCaseError> {
        Ok(Self {
            id: Uuid::now_v7(),
            name: template_name(name)?,
            kind,
            text: template_text(text)?,
            version: 1,
        })
    }

    pub fn restore(id: Uuid, name: String, kind: TemplateKind, text: String, version: i64) -> Self {
        Self {
            id,
            name,
            kind,
            text,
            version,
        }
    }

    pub fn updated(
        &self,
        name: String,
        kind: TemplateKind,
        text: String,
    ) -> Result<Self, UseCaseError> {
        Ok(Self {
            id: self.id,
            name: template_name(name)?,
            kind,
            text: template_text(text)?,
            version: self.version + 1,
        })
    }

    pub fn says_the_same_as(&self, other: &Self) -> bool {
        (&self.name, self.kind, &self.text) == (&other.name, other.kind, &other.text)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> TemplateKind {
        self.kind
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn version(&self) -> i64 {
        self.version
    }
}

pub fn template_limit_reached() -> UseCaseError {
    UseCaseError::validation("name", &format!("Você chegou a {MAX_TEMPLATES} modelos."))
}

fn template_name(name: String) -> Result<String, UseCaseError> {
    text::required("name", name, MAX_NAME, "Dê um nome ao modelo.")
}

fn template_text(value: String) -> Result<String, UseCaseError> {
    text::paragraph("text", Some(value), MAX_TEXT)?
        .ok_or_else(|| UseCaseError::validation("text", "Escreva ou cole o texto do modelo."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_has_a_name_and_a_text_within_the_limits_and_keeps_its_lines() {
        let new = |name: &str, text: &str| {
            ContractTemplate::new(name.into(), TemplateKind::Contract, text.into())
                .map_err(|error| error.body().error.field)
        };
        let saved = new(" Venda ", "Comprador: {comprador}\n\n<b>Valor</b>: {valor}")
            .ok()
            .unwrap();
        assert_eq!(saved.name(), "Venda");
        assert_eq!(
            saved.text(),
            "Comprador: {comprador}\n\n<b>Valor</b>: {valor}"
        );
        assert_eq!(saved.version(), 1);

        assert!(new(&"n".repeat(80), &"ç".repeat(30_000)).is_ok());
        let refused = |name: &str, text: &str| new(name, text).err().flatten();
        let (long_name, long_text) = ("n".repeat(81), "ç".repeat(30_001));
        for (name, text, field) in [
            ("", "Texto", "name"),
            (long_name.as_str(), "Texto", "name"),
            ("Venda", " \n ", "text"),
            ("Venda", long_text.as_str(), "text"),
            ("Venda", "Texto\u{0}", "text"),
        ] {
            assert_eq!(refused(name, text).as_deref(), Some(field), "{name}");
        }
    }
}
