use time::OffsetDateTime;
use uuid::Uuid;

/// Whether the chat reads the personal books of the owner, in the conversations of the owner.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonalBooksChoice {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub member_id: Uuid,
    pub enabled: bool,
    pub chosen_at: OffsetDateTime,
}
