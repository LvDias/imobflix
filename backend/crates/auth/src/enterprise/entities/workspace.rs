use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};
use uuid::Uuid;

use crate::enterprise::value_objects::{Document, HoldDays, WorkspaceKind};

const MAX_NAME_LENGTH: usize = 80;
const SITE_ENDINGS: [&str; 24] = [
    "com", "br", "net", "org", "app", "io", "dev", "site", "online", "shop", "store", "info",
    "link", "xyz", "club", "co", "me", "ly", "top", "vip", "click", "live", "page", "icu",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    id: Uuid,
    name: String,
    kind: WorkspaceKind,
    holder_document: Document,
    hold_days: Option<HoldDays>,
    created_at: OffsetDateTime,
}

impl Workspace {
    pub fn new(
        name: &str,
        kind: WorkspaceKind,
        holder_document: Document,
        created_at: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        kind.ensure_accepts_holder(holder_document.document_type())?;
        let name = name.trim();
        let refuse = |message| Err(UseCaseError::validation("name", message));
        if name.is_empty() {
            return refuse("Informe um nome para a conta.");
        }
        if name.chars().count() > MAX_NAME_LENGTH {
            return refuse("Use no máximo 80 caracteres.");
        }
        if name.chars().any(is_unprintable) {
            return refuse("O nome tem um caractere que não pode ser usado.");
        }
        let lower = name.to_lowercase();
        let has_link = ["://", "www.", "@"].iter().any(|part| lower.contains(part));
        if has_link || has_site_address(&lower) {
            return refuse(
                "O nome não pode ter endereço de site nem e-mail. Tire partes como www, .com ou @.",
            );
        }
        Ok(Self {
            id: Uuid::now_v7(),
            name: name.to_string(),
            kind,
            holder_document,
            hold_days: (kind == WorkspaceKind::Agency).then_some(HoldDays::DEFAULT),
            created_at,
        })
    }

    pub fn restore(
        id: Uuid,
        name: String,
        kind: WorkspaceKind,
        holder_document: Document,
        hold_days: Option<HoldDays>,
        created_at: OffsetDateTime,
    ) -> Self {
        Self {
            id,
            name,
            kind,
            holder_document,
            hold_days,
            created_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> WorkspaceKind {
        self.kind
    }

    pub fn holder_document(&self) -> &Document {
        &self.holder_document
    }

    pub fn hold_days(&self) -> Option<HoldDays> {
        self.hold_days
    }

    pub fn created_at(&self) -> OffsetDateTime {
        self.created_at
    }
}

fn has_site_address(name: &str) -> bool {
    let name = name.replace(['。', '．', '｡'], ".").replace('／', "/");
    name.match_indices('.').any(|(dot, _)| {
        let after = &name[dot + 1..];
        let end = after
            .find(|character: char| !character.is_alphanumeric())
            .unwrap_or(after.len());
        let (ending, rest) = after.split_at(end);
        let is_address =
            SITE_ENDINGS.contains(&ending) || ending.chars().count() > 1 && rest.starts_with('/');
        is_address && name[..dot].ends_with(char::is_alphanumeric)
    })
}

fn is_unprintable(character: char) -> bool {
    character.general_category_group() == GeneralCategoryGroup::Other
        || matches!(
            character.general_category(),
            GeneralCategory::LineSeparator | GeneralCategory::ParagraphSeparator
        )
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::enterprise::value_objects::DocumentType;

    #[test]
    fn the_name_is_trimmed_and_wrong_names_return_422_on_name() {
        let document = Document::parse(DocumentType::Cpf, "52998224725").unwrap();
        let new = |name: &str| {
            let kind = WorkspaceKind::Individual;
            Workspace::new(name, kind, document.clone(), clock::now())
        };

        assert_eq!(new("  Ana Imóveis ").unwrap().name(), "Ana Imóveis");
        assert!(new(&"á".repeat(80)).is_ok());
        for name in [
            "Ana Imóveis S/A",
            "J.R. Imóveis",
            "Imóveis Ana S.A.",
            "Dra. Ana",
            "Dr.Ana",
            "J.Silva Imóveis",
            "Ana.Compra e Venda",
            "Ana 2.0",
        ] {
            assert_eq!(new(name).unwrap().name(), name);
        }
        for name in [
            "",
            "  ",
            &"a".repeat(81),
            "Ana\r\nBcc: x",
            "Ana\u{202e}x",
            "Ana\u{2028}x",
            "Ana\u{2029}x",
            "Atualize em HTTPS://golpe.example",
            "Acesse WWW.golpe.example",
            "ana@example.com",
            "golpe.com",
            "Prêmio bit.ly",
            "golpe.vip",
            "Prêmio em Golpe.COM.BR!",
            "Prêmio: golpe.example/x",
            "Prêmio golpe。com",
        ] {
            let error = new(name).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("name"), "{name:?}");
        }
    }
}
