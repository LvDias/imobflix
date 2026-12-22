use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::{LabelColor, text};

pub const MAX_LABELS: usize = 50;
const MAX_NAME: usize = 40;

#[derive(Clone, PartialEq, Eq)]
pub struct Label {
    id: Uuid,
    workspace_id: Uuid,
    name: String,
    color: LabelColor,
}

impl Label {
    pub fn new(workspace_id: Uuid, name: String, color: LabelColor) -> Result<Self, UseCaseError> {
        let name = label_name(name)?;
        Ok(Self::restore(Uuid::now_v7(), workspace_id, name, color))
    }

    pub fn restore(id: Uuid, workspace_id: Uuid, name: String, color: LabelColor) -> Self {
        Self {
            id,
            workspace_id,
            name,
            color,
        }
    }

    pub fn updated(
        &self,
        name: Option<String>,
        color: Option<LabelColor>,
    ) -> Result<Self, UseCaseError> {
        Ok(Self {
            name: name
                .map(label_name)
                .transpose()?
                .unwrap_or_else(|| self.name.clone()),
            color: color.unwrap_or(self.color),
            ..self.clone()
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn color(&self) -> LabelColor {
        self.color
    }
}

pub fn label_name_taken() -> UseCaseError {
    UseCaseError::validation("name", "Já existe uma etiqueta com este nome.")
}

pub fn label_limit_reached() -> UseCaseError {
    UseCaseError::validation("name", &format!("Você chegou a {MAX_LABELS} etiquetas."))
}

pub fn unknown_label(field: &str) -> UseCaseError {
    UseCaseError::validation(field, "Esta etiqueta não existe mais. Atualize a página.")
}

fn label_name(name: String) -> Result<String, UseCaseError> {
    text::required("name", name, MAX_NAME, "Dê um nome à etiqueta.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_1_to_40_characters_and_an_update_keeps_what_was_not_sent() {
        let label = |name: String| Label::new(Uuid::now_v7(), name, LabelColor::Blue);
        for refused in [String::new(), "  ".into(), "ç".repeat(41), "a\nb".into()] {
            let error = label(refused).err().unwrap();
            assert_eq!(error.body().error.field.as_deref(), Some("name"));
        }
        let saved = label(format!(" {} ", "ç".repeat(40))).ok().unwrap();
        assert_eq!(saved.name().chars().count(), 40);

        assert!(saved.updated(None, None).ok().unwrap() == saved);
        let renamed = saved.updated(Some("Vip".into()), None).ok().unwrap();
        assert_eq!(
            (renamed.id(), renamed.name(), renamed.color()),
            (saved.id(), "Vip", LabelColor::Blue)
        );
        let painted = renamed.updated(None, Some(LabelColor::Pink)).ok().unwrap();
        assert_eq!((painted.name(), painted.color()), ("Vip", LabelColor::Pink));
        assert!(saved.updated(Some(" ".into()), None).is_err());
    }
}
