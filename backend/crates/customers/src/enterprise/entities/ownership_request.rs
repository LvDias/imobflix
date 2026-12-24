use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::Ownership;

const NOBODY_ATTENDS: &str = "Escolha um responsável por este cliente antes de pedir.";
const NEEDS_ANOTHER_ADMIN: &str = "Precisa de outro administrador para responder.";
const BROKER_LEFT: &str = "Quem precisa responder não participa mais da conta.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestSide {
    Broker,
    Agency,
}

impl RequestSide {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Broker => "broker",
            Self::Agency => "agency",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Broker, Self::Agency]
            .into_iter()
            .find(|side| side.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestStatus {
    Open,
    Accepted,
    Refused,
    Cancelled,
}

impl RequestStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Accepted => "accepted",
            Self::Refused => "refused",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Open, Self::Accepted, Self::Refused, Self::Cancelled]
            .into_iter()
            .find(|status| status.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgencyMember {
    pub id: Uuid,
    pub is_manager: bool,
}

/// Who asked to change who brought a customer, and who may answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnershipChange {
    pub to: Ownership,
    pub broker_member_id: Uuid,
    pub side: RequestSide,
    pub requested_by: Uuid,
}

impl OwnershipChange {
    pub fn ask(
        who: AgencyMember,
        owner_member_id: Option<Uuid>,
        assignee_member_id: Option<Uuid>,
        team: &[AgencyMember],
    ) -> Result<Self, UseCaseError> {
        let to = match owner_member_id {
            Some(_) => Ownership::Agency,
            None => Ownership::Broker,
        };
        let broker_member_id = owner_member_id
            .or(assignee_member_id)
            .ok_or_else(|| UseCaseError::Refused(NOBODY_ATTENDS.into()))?;
        let side = match (who.id == broker_member_id, who.is_manager) {
            (true, _) => RequestSide::Broker,
            (false, true) => RequestSide::Agency,
            (false, false) => return Err(UseCaseError::Forbidden),
        };
        let change = Self {
            to,
            broker_member_id,
            side,
            requested_by: who.id,
        };
        if !team.iter().any(|member| change.can_answer(*member)) {
            let message = match side {
                RequestSide::Broker => NEEDS_ANOTHER_ADMIN,
                RequestSide::Agency => BROKER_LEFT,
            };
            return Err(UseCaseError::Refused(message.into()));
        }
        Ok(change)
    }

    pub fn can_answer(&self, who: AgencyMember) -> bool {
        match self.side {
            RequestSide::Broker => who.is_manager && who.id != self.broker_member_id,
            RequestSide::Agency => who.id == self.broker_member_id,
        }
    }

    pub fn can_cancel(&self, who: AgencyMember) -> bool {
        who.id == self.requested_by
    }

    pub fn is_seen_by(&self, who: AgencyMember) -> bool {
        who.is_manager || who.id == self.broker_member_id
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct OwnershipRequest {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub change: OwnershipChange,
    pub reason: Option<String>,
    pub status: RequestStatus,
    pub created_at: OffsetDateTime,
    pub answered_at: Option<OffsetDateTime>,
    pub answered_by: Option<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(is_manager: bool) -> AgencyMember {
        AgencyMember {
            id: Uuid::now_v7(),
            is_manager,
        }
    }

    fn refused(result: Result<OwnershipChange, UseCaseError>) -> String {
        let error = result.unwrap_err();
        assert_eq!(error.status().as_u16(), 409);
        error.body().error.message
    }

    #[test]
    fn each_side_asks_and_only_the_other_answers() {
        let [ana, adm] = [member(true), member(true)];
        let [bia, caio] = [member(false), member(false)];
        let team = [ana, adm, bia, caio];
        for broker in [bia, adm] {
            for (owner, assignee, to) in [
                (Some(broker.id), Some(caio.id), Ownership::Agency),
                (None, Some(broker.id), Ownership::Broker),
            ] {
                let by_broker = OwnershipChange::ask(broker, owner, assignee, &team).unwrap();
                assert_eq!((by_broker.to, by_broker.side), (to, RequestSide::Broker));
                assert!(by_broker.can_answer(ana));
                assert!(!by_broker.can_answer(broker) && !by_broker.can_answer(caio));
                assert!(by_broker.can_cancel(broker) && !by_broker.can_cancel(ana));

                let by_agency = OwnershipChange::ask(ana, owner, assignee, &team).unwrap();
                assert_eq!((by_agency.to, by_agency.side), (to, RequestSide::Agency));
                assert_eq!(by_agency.broker_member_id, broker.id);
                assert!(by_agency.can_answer(broker));
                assert!(!by_agency.can_answer(ana) && !by_agency.can_answer(caio));
                assert!(by_agency.can_cancel(ana) && !by_agency.can_cancel(broker));

                assert!(by_agency.is_seen_by(ana) && by_agency.is_seen_by(broker));
                assert!(!by_agency.is_seen_by(caio));
            }
        }
    }

    #[test]
    fn a_request_nobody_could_answer_is_not_opened() {
        let [ana, bia, caio] = [member(true), member(false), member(false)];
        let team = [ana, bia, caio];
        for (owner, assignee) in [(Some(bia.id), Some(caio.id)), (None, Some(bia.id))] {
            let error = OwnershipChange::ask(caio, owner, assignee, &team).unwrap_err();
            assert_eq!(error.status().as_u16(), 403);
        }
        assert_eq!(
            refused(OwnershipChange::ask(ana, None, None, &team)),
            NOBODY_ATTENDS
        );
        let alone = OwnershipChange::ask(ana, Some(ana.id), None, &team);
        assert_eq!(refused(alone), NEEDS_ANOTHER_ADMIN);
        let without_bia = OwnershipChange::ask(ana, Some(bia.id), None, &[ana, caio]);
        assert_eq!(refused(without_bia), BROKER_LEFT);
    }
}
