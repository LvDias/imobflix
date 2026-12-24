use time::OffsetDateTime;
use uuid::Uuid;

pub const TEXT_VERSION: i16 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistantStatus {
    Off,
    NewText,
    On,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccountChoice {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub member_id: Uuid,
    pub enabled: bool,
    pub text_version: i16,
    pub chosen_at: OffsetDateTime,
}

impl AssistantStatus {
    pub fn of(latest: Option<&AccountChoice>) -> Self {
        match latest {
            Some(choice) if choice.enabled && choice.text_version == TEXT_VERSION => Self::On,
            Some(choice) if choice.enabled => Self::NewText,
            _ => Self::Off,
        }
    }
}
