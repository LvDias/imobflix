use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::HoldDays;

pub const RULE_TEXT_VERSION: i16 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleAcceptance {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub member_id: Uuid,
    pub text_version: i16,
    pub hold_days: HoldDays,
    pub accepted_at: OffsetDateTime,
}
