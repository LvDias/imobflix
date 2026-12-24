use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct Acceptance {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub member_id: Uuid,
    pub text_version: i16,
    pub accepted_at: OffsetDateTime,
}
