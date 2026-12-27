use shared_kernel::{UseCaseError, pasted_line};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::{Accent, Look, LookOrigin};

const MAX_NAME: usize = 60;

/// One that the account made. A site has a copy of it, so changing or deleting it changes no site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub version: i64,
    /// Only for the account.
    pub name: String,
    /// `from` is this same template.
    pub look: Look,
    pub accent: Accent,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl Template {
    pub fn new(
        workspace_id: Uuid,
        name: &str,
        (look, accent): (Look, Accent),
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        let id = Uuid::now_v7();
        Ok(Self {
            id,
            workspace_id,
            version: 1,
            name: template_name(name)?,
            look: of_template(look, id, 1),
            accent,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn require_version(&self, version: i64) -> Result<(), UseCaseError> {
        if self.version == version {
            Ok(())
        } else {
            Err(UseCaseError::Conflict("site_template".into()))
        }
    }

    pub fn changed(
        self,
        name: &str,
        (look, accent): (Look, Accent),
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        let version = self.version + 1;
        Ok(Self {
            version,
            name: template_name(name)?,
            look: of_template(look, self.id, version),
            accent,
            updated_at: now,
            ..self
        })
    }

    pub fn has_same_content(&self, other: &Self) -> bool {
        self.name == other.name
            && self.accent == other.accent
            && self.look.is_arranged_as(&other.look)
    }
}

fn of_template(look: Look, id: Uuid, version: i64) -> Look {
    Look {
        from: LookOrigin::Own { id, version },
        ..look
    }
}

fn template_name(value: &str) -> Result<String, UseCaseError> {
    let refused = |message| Err(UseCaseError::validation("name", message));
    let name = pasted_line(value).trim().to_string();
    if name.is_empty() {
        return refused("Dê um nome ao modelo.");
    }
    if name.chars().any(char::is_control) {
        return refused("Escreva o nome em uma linha só.");
    }
    if name.chars().count() > MAX_NAME {
        return refused("Use no máximo 60 caracteres.");
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_line_of_1_to_60_characters() {
        assert_eq!(template_name(" Meu\tmodelo ").unwrap(), "Meu modelo");
        assert_eq!(template_name(&"é".repeat(60)).unwrap().chars().count(), 60);
        for refused in ["", " \u{200b} ", "um\ndois", &"é".repeat(61)] {
            let error = template_name(refused).unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("name"), "{refused:?}");
        }
    }

    #[test]
    fn a_look_says_of_which_version_it_is_a_copy() {
        let made = (Look::default(), Accent::Blue);
        let now = OffsetDateTime::UNIX_EPOCH;
        let first = Template::new(Uuid::nil(), "Um", made.clone(), now).unwrap();
        let second = first.clone().changed("Dois", made, now).unwrap();
        let from = |version| LookOrigin::Own {
            id: first.id,
            version,
        };
        assert_eq!([first.look.from, second.look.from], [from(1), from(2)]);
        assert!(!first.has_same_content(&second));
        assert!(first.look.is_arranged_as(&second.look));
    }
}
