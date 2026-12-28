use std::fmt;

use shared_kernel::UseCaseError;
use shared_kernel::clock::business_date;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::RequestStatus;
use crate::enterprise::value_objects::text::{self, LONG, MIN_YEAR};
use crate::enterprise::value_objects::{
    LossReason, Ownership, PartyRole, ProposalSide, ProposalStatus, RecordKind, StageKind,
};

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
        /// None in a rental, which registers no value.
        sale_value_cents: Option<i64>,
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
    /// `Open` when the answer was undone. What came with a broker who left has no id, which is of the agency, and no
    /// status when the proposal was of a colleague.
    ProposalAnswered {
        proposal_id: Option<Uuid>,
        status: Option<ProposalStatus>,
        amount_cents: Option<i64>,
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
            Self::ProposalAnswered { .. } => "ProposalAnswered",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityTarget {
    Contact(Uuid),
    Deal(Uuid),
}

/// What a record of a proposal has when it has a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Proposal {
    pub made_by: ProposalSide,
    pub valid_until: Option<Date>,
    pub status: ProposalStatus,
    /// The one that this counter-offer answers.
    pub answers_id: Option<Uuid>,
}

impl Proposal {
    pub fn is_expired(&self, today: Date) -> bool {
        self.status == ProposalStatus::Open && self.valid_until.is_some_and(|day| day < today)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum ActivityContent {
    Record {
        target: ActivityTarget,
        kind: RecordKind,
        text: Option<String>,
        amount_cents: Option<i64>,
        proposal: Option<Proposal>,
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
                proposal,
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
                if let Some(proposal) = &proposal {
                    if kind != RecordKind::Proposal || !matches!(target, ActivityTarget::Deal(_)) {
                        return Err(UseCaseError::validation(
                            "proposal",
                            "Só a proposta de um negócio tem situação.",
                        ));
                    }
                    if amount_cents.is_none() {
                        return Err(UseCaseError::validation(
                            "amount_cents",
                            "Informe o valor da proposta.",
                        ));
                    }
                    let made_on = business_date(self.occurred_at);
                    if proposal.valid_until.is_some_and(|day| day < made_on) {
                        return Err(UseCaseError::validation(
                            "valid_until",
                            "O prazo não pode ser antes do dia da proposta.",
                        ));
                    }
                }
                ActivityContent::Record {
                    target,
                    kind,
                    text,
                    amount_cents: text::cents("amount_cents", amount_cents)?,
                    proposal,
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

    /// `Open` undoes the answer it has.
    pub fn answered(&self, version: i64, status: ProposalStatus) -> Result<Self, UseCaseError> {
        let mut data = self.data.clone();
        let ActivityContent::Record {
            proposal: Some(proposal),
            ..
        } = &mut data.content
        else {
            return Err(UseCaseError::NotFound("activity"));
        };
        if self.version != version {
            return Err(UseCaseError::Conflict("activity".into()));
        }
        if (proposal.status == ProposalStatus::Open) == (status == ProposalStatus::Open) {
            return Err(UseCaseError::Refused(
                "Esta proposta já tem outra situação. Desfaça a resposta antes de dar outra."
                    .into(),
            ));
        }
        proposal.status = status;
        Ok(Self::restore(self.id, self.workspace_id, version + 1, data))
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

    pub fn proposal(&self) -> Option<&Proposal> {
        match &self.data.content {
            ActivityContent::Record { proposal, .. } => proposal.as_ref(),
            ActivityContent::History { .. } => None,
        }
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
    use time::macros::{date, datetime};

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
            proposal: None,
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

    fn proposal(
        target: ActivityTarget,
        kind: RecordKind,
        amount_cents: Option<i64>,
        valid_until: Option<Date>,
    ) -> Result<Activity, UseCaseError> {
        let data = ActivityData {
            author_id: None,
            occurred_at: datetime!(2026-12-22 02:00 UTC),
            content: ActivityContent::Record {
                target,
                kind,
                text: None,
                amount_cents,
                proposal: Some(Proposal {
                    made_by: ProposalSide::Buyer,
                    valid_until,
                    status: ProposalStatus::Open,
                    answers_id: None,
                }),
            },
        };
        Activity::new(Uuid::now_v7(), data, NOW)
    }

    #[test]
    fn a_state_needs_a_deal_an_amount_and_a_deadline_that_is_not_before_the_proposal() {
        let deal = ActivityTarget::Deal(Uuid::now_v7());
        let contact = ActivityTarget::Contact(Uuid::now_v7());
        let kind = RecordKind::Proposal;
        // 23:00 of the 21st in São Paulo.
        assert!(proposal(deal, kind, Some(1), Some(date!(2026 - 12 - 21))).is_ok());
        assert!(proposal(deal, kind, Some(1), None).is_ok());
        for (result, field) in [
            (proposal(contact, kind, Some(1), None), "proposal"),
            (proposal(deal, RecordKind::Call, None, None), "proposal"),
            (proposal(deal, kind, None, None), "amount_cents"),
            (
                proposal(deal, kind, Some(1), Some(date!(2026 - 12 - 20))),
                "valid_until",
            ),
        ] {
            let error = result.unwrap_err();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }

    #[test]
    fn an_answer_is_undone_before_another_and_only_an_open_one_expires() {
        use ProposalStatus::{Accepted, Countered, Open, Refused, Withdrawn};
        let last_day = date!(2026 - 12 - 24);
        let deal = ActivityTarget::Deal(Uuid::now_v7());
        let open = proposal(deal, RecordKind::Proposal, Some(1), Some(last_day)).unwrap();
        let is_expired = |one: &Activity, today| one.proposal().unwrap().is_expired(today);
        assert!(!is_expired(&open, last_day));
        assert!(is_expired(&open, date!(2026 - 12 - 25)));
        let refusal = |result: Result<Activity, UseCaseError>| result.unwrap_err();
        assert!(matches!(
            refusal(open.answered(1, Open)),
            UseCaseError::Refused(_)
        ));
        for status in [Accepted, Refused, Withdrawn, Countered] {
            let answered = open.answered(1, status).unwrap();
            assert_eq!((answered.id(), answered.version()), (open.id(), 2));
            assert!(!is_expired(&answered, date!(2026 - 12 - 25)));
            assert!(matches!(
                refusal(answered.answered(1, Open)),
                UseCaseError::Conflict(_)
            ));
            assert!(matches!(
                refusal(answered.answered(2, Refused)),
                UseCaseError::Refused(_)
            ));
            let undone = answered.answered(2, Open).unwrap();
            assert!(undone.data() == open.data());
        }
        let line = record(RecordKind::Proposal, None, Some(1), NOW).unwrap();
        assert!(matches!(
            refusal(line.answered(1, Accepted)),
            UseCaseError::NotFound(_)
        ));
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
