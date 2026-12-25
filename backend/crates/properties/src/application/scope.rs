use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::usecases::property::{MANAGE, READ, READ_DOCUMENTS, WRITE};
use crate::enterprise::entities::{Listing, PropertyRecord};
use crate::enterprise::value_objects::BelongsTo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Without the owner, the exact address, the notes, the registry number, the files and the rental.
    Overview,
    Everything,
}

/// The one rule of who sees a property. `None` is answered as a property that does not exist.
pub struct Scope {
    workspace_id: Uuid,
    agency_member_id: Option<Uuid>,
    is_manager: bool,
    can_read: bool,
    can_write: bool,
    /// Without it, as the assistant, nobody is a captor, not even who was one before.
    can_be_captor: bool,
}

impl From<&Actor> for Scope {
    fn from(actor: &Actor) -> Self {
        let may = |permission| actor.require(permission).is_ok();
        Self {
            workspace_id: actor.workspace_id(),
            agency_member_id: actor.agency_member_id(),
            is_manager: may(MANAGE),
            can_read: may(READ),
            can_write: may(WRITE),
            can_be_captor: may(READ_DOCUMENTS),
        }
    }
}

impl Scope {
    pub fn access(&self, property: &PropertyRecord) -> Option<Access> {
        if property.workspace_id != self.workspace_id {
            return None;
        }
        match (self.agency_member_id, &property.listing) {
            (None, None) => Some(Access::Everything),
            (Some(_), Some(listing)) if self.can_read => {
                if self.is_manager || self.is_captor(listing) {
                    Some(Access::Everything)
                } else {
                    (listing.belongs_to == BelongsTo::Agency).then_some(Access::Overview)
                }
            }
            // A property without a side in an agency, or with one in an individual account, is a mistake: hidden.
            _ => None,
        }
    }

    pub fn is_captor(&self, listing: &Listing) -> bool {
        self.can_be_captor
            && self.agency_member_id.is_some()
            && listing.captor_member_id == self.agency_member_id
    }

    /// `member_id` counts only in an individual account, where who registered it also removes it.
    pub fn can_remove(&self, member_id: Uuid, property: &PropertyRecord) -> bool {
        self.can_write
            && self.access(property) == Some(Access::Everything)
            && match &property.listing {
                None => self.is_manager || property.registered_by_member_id == member_id,
                Some(listing) => {
                    self.is_captor(listing)
                        || (self.is_manager && listing.belongs_to == BelongsTo::Agency)
                }
            }
    }

    pub fn can_edit(&self, property: &PropertyRecord) -> bool {
        self.can_write && self.access(property) == Some(Access::Everything)
    }

    pub fn can_change_captor(&self, listing: &Listing) -> bool {
        self.can_write && self.is_manager && listing.belongs_to == BelongsTo::Agency
    }

    /// Who registers becomes the captor and sees the owner.
    pub fn listing(&self, chosen: Option<BelongsTo>) -> Result<Option<Listing>, UseCaseError> {
        let refuse = |message| Err(UseCaseError::validation("belongs_to", message));
        match (self.agency_member_id, chosen) {
            (None, None) => Ok(None),
            (None, Some(_)) => refuse("Esta conta não separa de quem é o imóvel."),
            (Some(_), _) if !self.can_be_captor => Err(UseCaseError::Forbidden),
            (Some(_), None) => refuse("Escolha para quem foi a autorização."),
            (Some(member_id), Some(belongs_to)) => Ok(Some(Listing {
                belongs_to,
                captor_member_id: Some(member_id),
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::enterprise::entities::Property;
    use crate::test_support::{actor, flat};

    const OWNER: &[&str] = &[READ, WRITE, MANAGE, READ_DOCUMENTS];
    const BROKER: &[&str] = &[READ, WRITE, READ_DOCUMENTS];
    const ASSISTANT: &[&str] = &[READ, WRITE];
    const FINANCE: &[&str] = &[READ_DOCUMENTS];

    fn property(workspace_id: Uuid, member_id: Uuid, listing: Option<Listing>) -> PropertyRecord {
        let today = date!(2026 - 12 - 25);
        let property = Property::new(workspace_id, member_id, listing, flat(), today);
        property.unwrap().record().clone()
    }

    fn listing(belongs_to: BelongsTo, captor_member_id: Option<Uuid>) -> Option<Listing> {
        Some(Listing {
            belongs_to,
            captor_member_id,
        })
    }

    #[test]
    fn each_role_sees_each_kind_of_property_as_the_table_says() {
        use Access::{Everything, Overview};
        let (agency, me, colleague) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let all = Some(Everything);
        let some = Some(Overview);
        // Of the agency by me, by a colleague and by nobody any more; of the broker, me and a colleague.
        for (role, permissions, sees, removes) in [
            (
                "owner",
                OWNER,
                [all, all, all, all, all],
                [true, true, true, true, false],
            ),
            (
                "broker",
                BROKER,
                [all, some, some, all, None],
                [true, false, false, true, false],
            ),
            (
                "assistant",
                ASSISTANT,
                [some, some, some, None, None],
                [false; 5],
            ),
            ("finance", FINANCE, [None; 5], [false; 5]),
            ("nobody", &[][..], [None; 5], [false; 5]),
        ] {
            let scope = Scope::from(&actor(agency, permissions).in_agency(me));
            let properties = [
                listing(BelongsTo::Agency, Some(me)),
                listing(BelongsTo::Agency, Some(colleague)),
                listing(BelongsTo::Agency, None),
                listing(BelongsTo::Captor, Some(me)),
                listing(BelongsTo::Captor, Some(colleague)),
            ]
            // Who registered it says nothing: the captor may have changed.
            .map(|listing| property(agency, me, listing));
            assert_eq!(
                properties.each_ref().map(|it| scope.access(it)),
                sees,
                "{role}"
            );
            let may = properties.each_ref().map(|it| scope.can_remove(me, it));
            assert_eq!(may, removes, "{role}");
            let edits = properties.each_ref().map(|it| scope.can_edit(it));
            assert_eq!(edits, sees.map(|access| access == all), "{role}");
            let change = properties
                .each_ref()
                .map(|it| scope.can_change_captor(it.listing.as_ref().unwrap()));
            let is_owner = role == "owner";
            assert_eq!(
                change,
                [is_owner, is_owner, is_owner, false, false],
                "{role}"
            );
        }
    }

    #[test]
    fn an_individual_account_sees_everything_as_before() {
        let (account, me) = (Uuid::now_v7(), Uuid::now_v7());
        let mine = property(account, me, None);
        let of_another = property(account, Uuid::now_v7(), None);
        for (permissions, removes) in [
            (OWNER, [true, true]),
            (BROKER, [true, false]),
            (ASSISTANT, [true, false]),
        ] {
            let scope = Scope::from(&actor(account, permissions));
            for property in [&mine, &of_another] {
                assert_eq!(scope.access(property), Some(Access::Everything));
                assert!(scope.can_edit(property));
            }
            let may = [&mine, &of_another].map(|it| scope.can_remove(me, it));
            assert_eq!(may, removes);
        }
    }

    #[test]
    fn a_property_of_another_account_or_of_the_other_kind_of_account_does_not_exist() {
        let (account, me) = (Uuid::now_v7(), Uuid::now_v7());
        let own = Scope::from(&actor(account, OWNER));
        let agency = Scope::from(&actor(account, OWNER).in_agency(me));
        let listed = listing(BelongsTo::Agency, Some(me));
        assert_eq!(own.access(&property(account, me, listed.clone())), None);
        assert_eq!(agency.access(&property(account, me, None)), None);
        let elsewhere = Uuid::now_v7();
        assert_eq!(own.access(&property(elsewhere, me, None)), None);
        assert_eq!(agency.access(&property(elsewhere, me, listed)), None);
    }

    #[test]
    fn the_side_is_chosen_only_in_an_agency_and_never_by_the_assistant() {
        let (account, me) = (Uuid::now_v7(), Uuid::now_v7());
        let status = |scope: &Scope, chosen| {
            let refused = scope.listing(chosen).unwrap_err();
            (refused.status().as_u16(), refused.body().error.field)
        };
        let field = Some("belongs_to".to_string());
        let own = Scope::from(&actor(account, ASSISTANT));
        assert_eq!(own.listing(None).unwrap(), None);
        assert_eq!(status(&own, Some(BelongsTo::Captor)), (422, field.clone()));
        let broker = Scope::from(&actor(account, BROKER).in_agency(me));
        assert_eq!(status(&broker, None), (422, field));
        for side in BelongsTo::ALL {
            let expected = listing(*side, Some(me));
            assert_eq!(broker.listing(Some(*side)).unwrap(), expected);
        }
        let assistant = Scope::from(&actor(account, ASSISTANT).in_agency(me));
        for chosen in [None, Some(BelongsTo::Agency)] {
            assert_eq!(status(&assistant, chosen), (403, None));
        }
    }
}
