use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::Listing;
use crate::enterprise::value_objects::{BelongsTo, SideRequestStatus};

const NO_CAPTOR: &str = "Escolha um captador para este imóvel antes de pedir.";
const NEEDS_ANOTHER_ADMIN: &str = "Precisa de outro administrador para responder.";
const CAPTOR_CANNOT_ANSWER: &str =
    "Quem cuida deste imóvel não pode mais responder. Escolha outro captador.";

/// Somebody of the agency who may answer for it or capture properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamMember {
    pub id: Uuid,
    pub is_manager: bool,
}

/// Who asked that a property changes side, and who may answer. The same rule as the origin of a customer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideChange {
    pub to: BelongsTo,
    /// When it was asked.
    pub captor_member_id: Uuid,
    pub requested_by: Uuid,
}

impl SideChange {
    pub fn ask(
        who: TeamMember,
        listing: &Listing,
        to: BelongsTo,
        team: &[TeamMember],
    ) -> Result<Self, UseCaseError> {
        if listing.belongs_to == to {
            return Err(UseCaseError::Conflict("property".into()));
        }
        let captor_member_id = listing
            .captor_member_id
            .ok_or_else(|| UseCaseError::Refused(NO_CAPTOR.into()))?;
        let is_captor = who.id == captor_member_id;
        if !is_captor && !who.is_manager {
            return Err(UseCaseError::Forbidden);
        }
        let change = Self {
            to,
            captor_member_id,
            requested_by: who.id,
        };
        if !team.iter().any(|member| change.can_answer(*member)) {
            let message = match is_captor {
                true => NEEDS_ANOTHER_ADMIN,
                false => CAPTOR_CANNOT_ANSWER,
            };
            return Err(UseCaseError::Refused(message.into()));
        }
        Ok(change)
    }

    pub fn can_answer(&self, who: TeamMember) -> bool {
        match self.requested_by == self.captor_member_id {
            true => who.is_manager && who.id != self.captor_member_id,
            false => who.id == self.captor_member_id,
        }
    }

    pub fn can_cancel(&self, who: TeamMember) -> bool {
        who.id == self.requested_by
    }

    /// Whether the property still is as it was when this was asked.
    pub fn is_of(&self, listing: Option<&Listing>) -> bool {
        listing.is_some_and(|listing| {
            listing.belongs_to != self.to && listing.captor_member_id == Some(self.captor_member_id)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideRequest {
    pub id: Uuid,
    pub property_id: Uuid,
    pub change: SideChange,
    pub status: SideRequestStatus,
    pub created_at: OffsetDateTime,
    pub answered_at: Option<OffsetDateTime>,
    pub answered_by: Option<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(is_manager: bool) -> TeamMember {
        TeamMember {
            id: Uuid::now_v7(),
            is_manager,
        }
    }

    fn refused(result: Result<SideChange, UseCaseError>) -> String {
        let error = result.unwrap_err();
        assert_eq!(error.status().as_u16(), 409);
        error.body().error.message
    }

    #[test]
    fn each_side_asks_and_only_the_other_answers() {
        let [ana, adm] = [member(true), member(true)];
        let [bia, caio] = [member(false), member(false)];
        let team = [ana, adm, bia, caio];
        for captor in [bia, adm] {
            for (from, to) in [
                (BelongsTo::Agency, BelongsTo::Captor),
                (BelongsTo::Captor, BelongsTo::Agency),
            ] {
                let listing = Listing {
                    belongs_to: from,
                    captor_member_id: Some(captor.id),
                };
                let by_captor = SideChange::ask(captor, &listing, to, &team).unwrap();
                assert!(by_captor.can_answer(ana));
                assert!(!by_captor.can_answer(captor) && !by_captor.can_answer(caio));
                assert!(by_captor.can_cancel(captor) && !by_captor.can_cancel(ana));

                let by_agency = SideChange::ask(ana, &listing, to, &team).unwrap();
                assert!(by_agency.can_answer(captor));
                assert!(!by_agency.can_answer(ana) && !by_agency.can_answer(caio));
                assert!(by_agency.can_cancel(ana) && !by_agency.can_cancel(captor));

                assert!(by_agency.is_of(Some(&listing)));
                for changed in [
                    None,
                    Some(Listing {
                        belongs_to: to,
                        ..listing.clone()
                    }),
                    Some(Listing {
                        captor_member_id: Some(caio.id),
                        ..listing.clone()
                    }),
                ] {
                    assert!(!by_agency.is_of(changed.as_ref()));
                }
            }
        }
    }

    #[test]
    fn a_request_nobody_could_answer_is_not_opened() {
        let [ana, bia, caio] = [member(true), member(false), member(false)];
        let of = |captor_member_id| Listing {
            belongs_to: BelongsTo::Agency,
            captor_member_id,
        };
        let team = [ana, bia, caio];
        let ask = |who, captor, team: &[TeamMember]| {
            SideChange::ask(who, &of(captor), BelongsTo::Captor, team)
        };
        let by_colleague = ask(caio, Some(bia.id), &team).unwrap_err();
        assert_eq!(by_colleague.status().as_u16(), 403);
        assert_eq!(refused(ask(ana, None, &team)), NO_CAPTOR);
        assert_eq!(refused(ask(ana, Some(ana.id), &team)), NEEDS_ANOTHER_ADMIN);
        assert_eq!(
            refused(ask(ana, Some(bia.id), &[ana, caio])),
            CAPTOR_CANNOT_ANSWER
        );
        let same = SideChange::ask(ana, &of(Some(bia.id)), BelongsTo::Agency, &team);
        assert!(matches!(same, Err(UseCaseError::Conflict(_))));
    }
}
