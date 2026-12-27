use std::fmt;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::RequestStatus;
use crate::enterprise::value_objects::text::{self, LONG, MIN_YEAR};
use crate::enterprise::value_objects::{LossReason, Ownership, PartyRole, RecordKind, StageKind};

#[derive(Clone, PartialEq, Eq)]
pub enum HistoryChange {
    DealCreated,
    StageChanged {
        from: String,
        to: String,
        kinds: Option<[StageKind; 2]>,
    },
    ValueChanged {
        from: Option<i64>,
        to: Option<i64>,
    },
    AssigneeAdded {
        user_id: Uuid,
    },
    AssigneeRemoved {
        user_id: Uuid,
    },
    PartyAdded {
        contact_id: Uuid,
        role: PartyRole,
    },
    PartyRemoved {
        contact_id: Uuid,
        role: PartyRole,
    },
    PartyRoleChanged {
        contact_id: Uuid,
        from: PartyRole,
        to: PartyRole,
    },
    DealClosed {
        sale_value_cents: i64,
    },
    /// Without a reason, a colleague marked it before the broker left with it.
    DealLost {
        reason: Option<LossReason>,
        text: Option<String>,
    },
    DealReopened {
        reason: Option<String>,
    },
    SiteForm {
        contact_id: Uuid,
        form_name: String,
        message: Option<String>,
    },
    OwnershipRequested {
        contact_id: Uuid,
        to: Ownership,
    },
    OwnershipAnswered {
        contact_id: Uuid,
        to: Ownership,
        status: RequestStatus,
    },
    ContactEdited {
        contact_id: Uuid,
        fields: Vec<String>,
    },
    ContactMerged {
        contact_id: Uuid,
    },
    ContactAssigned {
        contact_id: Uuid,
    },
    DealEdited {
        fields: Vec<String>,
    },
    /// The ids, never the names, of who referred the customer before and after. No screen shows the reason.
    ReferralChanged {
        contact_id: Uuid,
        referrer_ids: Vec<Uuid>,
        reason: Option<String>,
    },
    ReferralRemoved {
        contact_id: Uuid,
        referrer_ids: Vec<Uuid>,
        reason: Option<String>,
    },
}

impl fmt::Debug for HistoryChange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::DealCreated => "DealCreated",
            Self::StageChanged { .. } => "StageChanged",
            Self::ValueChanged { .. } => "ValueChanged",
            Self::AssigneeAdded { .. } => "AssigneeAdded",
            Self::AssigneeRemoved { .. } => "AssigneeRemoved",
            Self::PartyAdded { .. } => "PartyAdded",
            Self::PartyRemoved { .. } => "PartyRemoved",
            Self::PartyRoleChanged { .. } => "PartyRoleChanged",
            Self::DealClosed { .. } => "DealClosed",
            Self::DealLost { .. } => "DealLost",
            Self::DealReopened { .. } => "DealReopened",
            Self::SiteForm { .. } => "SiteForm",
            Self::OwnershipRequested { .. } => "OwnershipRequested",
            Self::OwnershipAnswered { .. } => "OwnershipAnswered",
            Self::ContactEdited { .. } => "ContactEdited",
            Self::ContactMerged { .. } => "ContactMerged",
            Self::ContactAssigned { .. } => "ContactAssigned",
            Self::DealEdited { .. } => "DealEdited",
            Self::ReferralChanged { .. } => "ReferralChanged",
            Self::ReferralRemoved { .. } => "ReferralRemoved",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityTarget {
    Contact(Uuid),
    Deal(Uuid),
}

#[derive(Clone, PartialEq, Eq)]
pub enum ActivityContent {
    Record {
        target: ActivityTarget,
        kind: RecordKind,
        text: Option<String>,
        amount_cents: Option<i64>,
    },
    History {
        deal_id: Option<Uuid>,
        change: HistoryChange,
    },
}

#[derive(Clone, PartialEq, Eq)]
pub struct ActivityData {
    pub author_id: Option<Uuid>,
    pub occurred_at: OffsetDateTime,
    pub content: ActivityContent,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Activity {
    id: Uuid,
    workspace_id: Uuid,
    version: i64,
    data: ActivityData,
}

impl ActivityData {
    fn validated(self, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        if self.occurred_at > now {
            return Err(UseCaseError::validation(
                "occurred_at",
                "Use uma data que já passou.",
            ));
        }
        if self.occurred_at.year() < MIN_YEAR {
            return Err(UseCaseError::validation(
                "occurred_at",
                "Informe uma data válida.",
            ));
        }
        let content = match self.content {
            ActivityContent::Record {
                target,
                kind,
                text,
                amount_cents,
            } => {
                let text = text::paragraph("text", text, LONG)?;
                if kind == RecordKind::Note && text.is_none() {
                    return Err(UseCaseError::validation("text", "Escreva a anotação."));
                }
                if kind != RecordKind::Proposal && amount_cents.is_some() {
                    return Err(UseCaseError::validation(
                        "amount_cents",
                        "Só a proposta tem valor.",
                    ));
                }
                ActivityContent::Record {
                    target,
                    kind,
                    text,
                    amount_cents: text::cents("amount_cents", amount_cents)?,
                }
            }
            history => history,
        };
        Ok(Self { content, ..self })
    }
}

impl Activity {
    pub fn new(
        workspace_id: Uuid,
        data: ActivityData,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        let data = data.validated(now)?;
        Ok(Self::restore(Uuid::now_v7(), workspace_id, 1, data))
    }

    pub fn updated(&self, data: ActivityData, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        let data = data.validated(now)?;
        Ok(Self::restore(
            self.id,
            self.workspace_id,
            self.version + 1,
            data,
        ))
    }

    pub fn restore(id: Uuid, workspace_id: Uuid, version: i64, data: ActivityData) -> Self {
        Self {
            id,
            workspace_id,
            version,
            data,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn data(&self) -> &ActivityData {
        &self.data
    }

    pub fn deal_id(&self) -> Option<Uuid> {
        match self.data.content {
            ActivityContent::Record {
                target: ActivityTarget::Deal(deal_id),
                ..
            } => Some(deal_id),
            ActivityContent::History { deal_id, .. } => deal_id,
            ActivityContent::Record { .. } => None,
        }
    }
}

impl fmt::Debug for Activity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Activity({}, ..)", self.id)
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::datetime;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-22 12:00 UTC);

    fn record(
        kind: RecordKind,
        text: Option<&str>,
        amount_cents: Option<i64>,
        occurred_at: OffsetDateTime,
    ) -> Result<Activity, UseCaseError> {
        let content = ActivityContent::Record {
            target: ActivityTarget::Contact(Uuid::now_v7()),
            kind,
            text: text.map(String::from),
            amount_cents,
        };
        let data = ActivityData {
            author_id: Some(Uuid::now_v7()),
            occurred_at,
            content,
        };
        Activity::new(Uuid::now_v7(), data, NOW)
    }

    #[test]
    fn records_need_a_past_date_a_text_in_notes_and_an_amount_only_in_proposals() {
        assert!(record(RecordKind::Call, None, None, NOW).is_ok());
        assert!(record(RecordKind::Proposal, None, Some(0), NOW).is_ok());
        for (result, field) in [
            (
                record(RecordKind::Call, None, None, NOW + Duration::SECOND),
                "occurred_at",
            ),
            (
                record(
                    RecordKind::Call,
                    None,
                    None,
                    datetime!(0000-01-01 00:00 +23:00),
                ),
                "occurred_at",
            ),
            (record(RecordKind::Note, Some(" "), None, NOW), "text"),
            (
                record(RecordKind::Visit, None, Some(1), NOW),
                "amount_cents",
            ),
            (
                record(RecordKind::Proposal, None, Some(-1), NOW),
                "amount_cents",
            ),
        ] {
            let error = result.unwrap_err();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }

    #[test]
    fn debug_hides_what_people_typed() {
        let activity = record(RecordKind::Note, Some("segredo"), None, NOW).unwrap();
        assert!(!format!("{activity:?}").contains("segredo"));
        let change = HistoryChange::DealReopened {
            reason: Some("segredo".into()),
        };
        assert_eq!(format!("{change:?}"), "DealReopened");
    }
}
