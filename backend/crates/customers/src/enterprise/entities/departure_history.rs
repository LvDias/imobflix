use uuid::Uuid;

use super::{ActivityContent, HistoryChange};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryFate {
    Goes,
    GoesWithoutText,
    OnlyKindAndDate,
    Stays,
}

/// An entry of the history of a customer or deal that goes with the broker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryAtDeparture {
    pub was_written_by_the_broker: bool,
    /// The deal also has someone who does not go.
    pub has_someone_left_out: bool,
    /// Of an answer: the broker also registered the proposal.
    pub answers_own_proposal: bool,
}

impl EntryAtDeparture {
    /// `goes` says whether a customer goes with the broker. The loss reason of a deal goes only
    /// when its last `DealLost` goes.
    pub fn fate(self, content: &ActivityContent, goes: impl Fn(Uuid) -> bool) -> EntryFate {
        let change = match content {
            ActivityContent::Record { .. } => {
                return match (self.was_written_by_the_broker, self.has_someone_left_out) {
                    (false, _) => EntryFate::OnlyKindAndDate,
                    (true, true) => EntryFate::GoesWithoutText,
                    (true, false) => EntryFate::Goes,
                };
            }
            ActivityContent::History { change, .. } => change,
        };
        match change {
            HistoryChange::DealCreated
            | HistoryChange::StageChanged { .. }
            | HistoryChange::ValueChanged { .. } => EntryFate::Goes,
            HistoryChange::PartyAdded { contact_id, .. }
            | HistoryChange::PartyRemoved { contact_id, .. }
            | HistoryChange::PartyRoleChanged { contact_id, .. }
                if goes(*contact_id) =>
            {
                EntryFate::Goes
            }
            HistoryChange::DealLost { .. } => {
                if self.was_written_by_the_broker && !self.has_someone_left_out {
                    EntryFate::Goes
                } else {
                    EntryFate::OnlyKindAndDate
                }
            }
            HistoryChange::ProposalAnswered { .. } if self.was_written_by_the_broker => {
                if self.answers_own_proposal {
                    EntryFate::Goes
                } else {
                    EntryFate::OnlyKindAndDate
                }
            }
            // Someone left out, a colleague, or a matter of the agency.
            HistoryChange::PartyAdded { .. }
            | HistoryChange::PartyRemoved { .. }
            | HistoryChange::PartyRoleChanged { .. }
            | HistoryChange::AssigneeAdded { .. }
            | HistoryChange::AssigneeRemoved { .. }
            | HistoryChange::DealClosed { .. }
            | HistoryChange::DealReopened { .. }
            | HistoryChange::SiteForm { .. }
            | HistoryChange::OwnershipRequested { .. }
            | HistoryChange::OwnershipAnswered { .. }
            | HistoryChange::ContactEdited { .. }
            | HistoryChange::ContactMerged { .. }
            | HistoryChange::ContactAssigned { .. }
            | HistoryChange::DealEdited { .. }
            | HistoryChange::ReferralChanged { .. }
            | HistoryChange::ReferralRemoved { .. }
            | HistoryChange::ProposalAnswered { .. } => EntryFate::Stays,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::ActivityTarget;
    use crate::enterprise::value_objects::{
        LossReason, Ownership, PartyRole, ProposalStatus, RecordKind,
    };

    const MINE: Uuid = Uuid::from_u128(1);
    const OTHER: Uuid = Uuid::from_u128(2);

    fn fate(content: &ActivityContent, by_the_broker: bool, left_out: bool) -> EntryFate {
        EntryAtDeparture {
            was_written_by_the_broker: by_the_broker,
            has_someone_left_out: left_out,
            answers_own_proposal: false,
        }
        .fate(content, |id| id == MINE)
    }

    fn history(change: HistoryChange) -> ActivityContent {
        ActivityContent::History {
            deal_id: Some(OTHER),
            change,
        }
    }

    #[test]
    fn a_text_goes_only_when_the_broker_wrote_it_and_nobody_is_left_out() {
        use EntryFate::{Goes, GoesWithoutText, OnlyKindAndDate};
        let proposal = ActivityContent::Record {
            target: ActivityTarget::Deal(OTHER),
            kind: RecordKind::Proposal,
            text: Some("segredo".into()),
            amount_cents: Some(1),
            proposal: None,
        };
        let lost = history(HistoryChange::DealLost {
            reason: Some(LossReason::Other),
            text: Some("segredo".into()),
        });
        for (by_the_broker, left_out, record, loss) in [
            (true, false, Goes, Goes),
            (true, true, GoesWithoutText, OnlyKindAndDate),
            (false, false, OnlyKindAndDate, OnlyKindAndDate),
            (false, true, OnlyKindAndDate, OnlyKindAndDate),
        ] {
            assert_eq!(fate(&proposal, by_the_broker, left_out), record);
            assert_eq!(fate(&lost, by_the_broker, left_out), loss);
            let answer = history(HistoryChange::ProposalAnswered {
                proposal_id: Some(MINE),
                status: Some(ProposalStatus::Accepted),
                amount_cents: Some(1),
            });
            for (answers_own_proposal, whole) in [(true, Goes), (false, OnlyKindAndDate)] {
                let at_departure = EntryAtDeparture {
                    was_written_by_the_broker: by_the_broker,
                    has_someone_left_out: left_out,
                    answers_own_proposal,
                };
                let answered = if by_the_broker {
                    whole
                } else {
                    EntryFate::Stays
                };
                assert_eq!(at_departure.fate(&answer, |_| true), answered);
            }
        }
    }

    #[test]
    fn the_automatic_history_goes_without_who_is_left_out_and_without_the_agency() {
        let role = PartyRole::Buyer;
        let party = |contact_id| {
            [
                HistoryChange::PartyAdded { contact_id, role },
                HistoryChange::PartyRemoved { contact_id, role },
                HistoryChange::PartyRoleChanged {
                    contact_id,
                    from: role,
                    to: PartyRole::Seller,
                },
            ]
        };
        let deal = [
            HistoryChange::DealCreated,
            HistoryChange::StageChanged {
                from: "Novo".into(),
                to: "Visita".into(),
                kinds: None,
            },
            HistoryChange::ValueChanged {
                from: None,
                to: Some(1),
            },
        ];
        for change in deal.into_iter().chain(party(MINE)) {
            let content = history(change.clone());
            assert_eq!(fate(&content, false, true), EntryFate::Goes, "{change:?}");
        }
        let agency = [
            HistoryChange::AssigneeAdded { user_id: MINE },
            HistoryChange::AssigneeRemoved { user_id: MINE },
            HistoryChange::DealClosed {
                sale_value_cents: Some(1),
            },
            HistoryChange::DealReopened { reason: None },
            HistoryChange::SiteForm {
                contact_id: MINE,
                form_name: "Site".into(),
                message: None,
            },
            HistoryChange::OwnershipRequested {
                contact_id: MINE,
                to: Ownership::Agency,
            },
            HistoryChange::ContactEdited {
                contact_id: MINE,
                fields: vec!["name".into()],
            },
            HistoryChange::ContactMerged { contact_id: MINE },
            HistoryChange::ContactAssigned { contact_id: MINE },
            HistoryChange::DealEdited {
                fields: vec!["description".into()],
            },
        ];
        for change in agency.into_iter().chain(party(OTHER)) {
            let content = history(change.clone());
            assert_eq!(fate(&content, true, false), EntryFate::Stays, "{change:?}");
        }
    }
}
