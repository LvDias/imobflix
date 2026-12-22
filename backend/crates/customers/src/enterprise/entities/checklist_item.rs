use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::text;

pub const MAX_CHECKLIST_ITEMS: usize = 50;

#[derive(Clone, PartialEq, Eq)]
pub struct ChecklistItem {
    id: Uuid,
    workspace_id: Uuid,
    deal_id: Uuid,
    version: i64,
    text: String,
    done: bool,
}

impl ChecklistItem {
    pub fn new(
        workspace_id: Uuid,
        deal_id: Uuid,
        text: String,
        done: bool,
    ) -> Result<Self, UseCaseError> {
        let text = item_text(text)?;
        Ok(Self::restore(
            Uuid::now_v7(),
            workspace_id,
            deal_id,
            1,
            text,
            done,
        ))
    }

    pub fn restore(
        id: Uuid,
        workspace_id: Uuid,
        deal_id: Uuid,
        version: i64,
        text: String,
        done: bool,
    ) -> Self {
        Self {
            id,
            workspace_id,
            deal_id,
            version,
            text,
            done,
        }
    }

    pub fn updated(&self, text: Option<String>, done: Option<bool>) -> Result<Self, UseCaseError> {
        let mut item = self.clone();
        if let Some(text) = text {
            item.text = item_text(text)?;
        }
        item.done = done.unwrap_or(self.done);
        if item != *self {
            item.version += 1;
        }
        Ok(item)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn deal_id(&self) -> Uuid {
        self.deal_id
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn done(&self) -> bool {
        self.done
    }
}

pub fn checklist_limit_reached() -> UseCaseError {
    UseCaseError::validation(
        "text",
        &format!("A lista chegou a {MAX_CHECKLIST_ITEMS} itens."),
    )
}

fn item_text(value: String) -> Result<String, UseCaseError> {
    text::required("text", value, text::TITLE, "Escreva o item.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_moves_only_when_the_item_changes() {
        let item = |text: String| ChecklistItem::new(Uuid::now_v7(), Uuid::now_v7(), text, false);
        for refused in [" ".to_string(), "a".repeat(201), "a\nb".into()] {
            let error = item(refused).err().unwrap();
            assert_eq!(error.body().error.field.as_deref(), Some("text"));
        }
        let saved = item(" Pedir a matrícula ".into()).ok().unwrap();
        assert_eq!((saved.version(), saved.text()), (1, "Pedir a matrícula"));

        let same = saved.updated(Some("Pedir a matrícula".into()), Some(false));
        assert!(same.ok().unwrap() == saved);
        let ticked = saved.updated(None, Some(true)).ok().unwrap();
        assert_eq!((ticked.version(), ticked.done()), (2, true));
        assert_eq!(ticked.text(), saved.text());
        assert!(saved.updated(Some(" ".into()), None).is_err());
    }
}
