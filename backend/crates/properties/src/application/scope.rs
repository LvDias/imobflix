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

/// An account that takes part in the catalogue now, and the captors who do too. A function that takes it reads something
/// of another account, and one that takes a `workspace_id` never does. Only the adapter in `app` makes one, of the
/// `CatalogueReader` that the entrance of the catalogue gave: a test reads the source for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogueViewer {
    workspace_id: Uuid,
    captors: Vec<Uuid>,
}

impl CatalogueViewer {
    pub fn admitted(workspace_id: Uuid, captors: Vec<Uuid>) -> Self {
        Self {
            workspace_id,
            captors,
        }
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    /// Whose offers may be read. The own account is one of them.
    pub fn captors(&self) -> &[Uuid] {
        &self.captors
    }
}

/// Which properties a query reads: the same as `Scope::access` and `Scope::can_remove`, for the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenBy {
    pub workspace_id: Uuid,
    pub reach: Reach,
    /// Who the captor, or who registered it, has to be.
    pub member_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// All of an individual account.
    Account,
    /// Of an individual account, only the ones that the member registered.
    Registered,
    /// All of an agency.
    Agency,
    /// The agency's ones, without the anonymized, and the ones of the captor.
    Team,
    /// Only the ones of the captor.
    Captor,
    Nothing,
}

impl Reach {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Registered => "registered",
            Self::Agency => "agency",
            Self::Team => "team",
            Self::Captor => "captor",
            Self::Nothing => "nothing",
        }
    }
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
        self.access_to(HeldListing {
            listing: property.listing.as_ref(),
            is_removed: false,
            is_anonymized: property.anonymized_at.is_some(),
            is_leaving: property.is_leaving,
        })
    }

    fn access_to(&self, held: HeldListing<'_>) -> Option<Access> {
        match (self.agency_member_id, held.listing) {
            (None, None) => Some(Access::Everything),
            (Some(_), Some(listing)) if self.can_read => {
                if self.is_manager || (self.is_captor(listing) && !held.is_leaving) {
                    Some(Access::Everything)
                } else {
                    // An emptied one would tell the team that its owner was anonymized.
                    let is_shown = listing.belongs_to == BelongsTo::Agency && !held.is_anonymized;
                    is_shown.then_some(Access::Overview)
                }
            }
            // A property without a side in an agency, or with one in an individual account, is a mistake: hidden.
            _ => None,
        }
    }

    /// The ones whose `access` is at least this.
    pub fn seen(&self, at_least: Access) -> SeenBy {
        let captor = self.captor_id();
        let reach = match (self.agency_member_id, at_least) {
            (None, _) => Reach::Account,
            (Some(_), _) if !self.can_read => Reach::Nothing,
            (Some(_), _) if self.is_manager => Reach::Agency,
            (Some(_), Access::Overview) => Reach::Team,
            (Some(_), Access::Everything) => Reach::Captor,
        };
        self.reading(reach, captor)
    }

    /// The ones that `can_remove` allows.
    pub fn removable(&self, member_id: Uuid) -> SeenBy {
        let captor = self.captor_id();
        match self.agency_member_id {
            _ if !self.can_write => self.reading(Reach::Nothing, None),
            None if self.is_manager => self.reading(Reach::Account, None),
            None => self.reading(Reach::Registered, Some(member_id)),
            Some(_) if !self.can_read => self.reading(Reach::Nothing, None),
            Some(_) if self.is_manager => self.reading(Reach::Team, captor),
            Some(_) => self.reading(Reach::Captor, captor),
        }
    }

    fn reading(&self, reach: Reach, member_id: Option<Uuid>) -> SeenBy {
        SeenBy {
            workspace_id: self.workspace_id,
            reach,
            member_id,
        }
    }

    /// The ones that the person captures now, also for who sees all. `None` for who cannot be a captor.
    pub fn captured(&self) -> Option<SeenBy> {
        let captor = self.captor_id().filter(|_| self.can_read)?;
        Some(self.reading(Reach::Captor, Some(captor)))
    }

    /// Who saves one that may be repeated is never told, because the other may be hidden from them. These
    /// see all of an agency, and read it later.
    pub fn manages(&self) -> bool {
        self.agency_member_id.is_some() && self.can_read && self.is_manager
    }

    /// Who the person is as a captor. `None` for who cannot be one.
    pub fn captor_id(&self) -> Option<Uuid> {
        self.agency_member_id.filter(|_| self.can_be_captor)
    }

    pub fn is_captor(&self, listing: &Listing) -> bool {
        self.captor_id().is_some() && listing.captor_member_id == self.captor_id()
    }

    /// `member_id` counts only in an individual account, where who registered it also removes it.
    pub fn can_remove(&self, member_id: Uuid, property: &PropertyRecord) -> bool {
        self.can_edit(property)
            && match &property.listing {
                None => self.is_manager || property.registered_by_member_id == member_id,
                Some(listing) => {
                    self.is_captor(listing)
                        || (self.is_manager && listing.belongs_to == BelongsTo::Agency)
                }
            }
    }

    pub fn can_edit(&self, property: &PropertyRecord) -> bool {
        self.can_write && !property.is_leaving && self.access(property) == Some(Access::Everything)
    }

    /// Not in the own property of another broker, also for who manages: it only names customers of theirs.
    pub fn can_change_owners(&self, property: &PropertyRecord) -> bool {
        self.can_edit(property)
            && property.listing.as_ref().is_none_or(|listing| {
                listing.belongs_to == BelongsTo::Agency || self.is_captor(listing)
            })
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

/// What the rule asks of a property.
#[derive(Clone, Copy)]
pub struct HeldListing<'a> {
    pub listing: Option<&'a Listing>,
    pub is_removed: bool,
    pub is_anonymized: bool,
    /// Its broker left the agency, and it waits to go too.
    pub is_leaving: bool,
}

const LEAVING: &str = "O corretor deste imóvel saiu da imobiliária. O imóvel só pode ser lido.";

/// Who writes in a property, with whose it was when the request read it, before any lock. `None` in an
/// individual account.
pub struct Writer<'a> {
    pub actor: &'a Actor,
    pub listing: Option<Listing>,
}

impl<'a> Writer<'a> {
    pub fn of(actor: &'a Actor, property: &PropertyRecord) -> Self {
        Self {
            actor,
            listing: property.listing.clone(),
        }
    }

    /// Asked again about the locked row, because the captor may have changed since.
    pub fn check(&self, held: HeldListing<'_>) -> Result<(), UseCaseError> {
        match Scope::from(self.actor).access_to(held) {
            Some(Access::Everything) if held.is_leaving => {
                Err(UseCaseError::Refused(LEAVING.into()))
            }
            Some(Access::Everything) if held.listing == self.listing.as_ref() => Ok(()),
            Some(Access::Everything) => Err(UseCaseError::Conflict("property".into())),
            // The team does not see a removed one.
            Some(Access::Overview) if !held.is_removed => Err(UseCaseError::Forbidden),
            _ => Err(UseCaseError::NotFound("property")),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;
    use time::macros::date;

    use super::*;
    use crate::enterprise::entities::Property;
    use crate::test_support::{actor, flat};

    const OWNER: &[&str] = &[READ, WRITE, MANAGE, READ_DOCUMENTS];
    const BROKER: &[&str] = &[READ, WRITE, READ_DOCUMENTS];
    const ASSISTANT: &[&str] = &[READ, WRITE];
    /// No role has it today.
    const READING_MANAGER: &[&str] = &[READ, MANAGE, READ_DOCUMENTS];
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
    fn who_writes_is_checked_again_about_the_locked_property() {
        let (agency, me, colleague) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let mine = listing(BelongsTo::Agency, Some(me));
        let given = listing(BelongsTo::Agency, Some(colleague));
        let taken = listing(BelongsTo::Captor, Some(colleague));
        let status = |permissions, read: &Option<Listing>, held: &Option<Listing>, state| {
            let (is_removed, is_anonymized, is_leaving) = state;
            let actor = actor(agency, permissions).in_agency(me);
            let writer = Writer {
                actor: &actor,
                listing: read.clone(),
            };
            let checked = writer.check(HeldListing {
                listing: held.as_ref(),
                is_removed,
                is_anonymized,
                is_leaving,
            });
            checked.map_or_else(|error| error.status().as_u16(), |()| 200)
        };
        let there = (false, false, false);
        assert_eq!(status(BROKER, &mine, &mine, there), 200);
        // What a removed or an emptied one takes is answered by each write.
        assert_eq!(status(BROKER, &mine, &mine, (true, true, false)), 200);
        assert_eq!(status(BROKER, &mine, &given, there), 403);
        assert_eq!(status(BROKER, &mine, &given, (true, false, false)), 404);
        assert_eq!(status(BROKER, &mine, &given, (false, true, false)), 404);
        assert_eq!(status(BROKER, &mine, &taken, there), 404);
        assert_eq!(status(BROKER, &mine, &None, there), 404);
        assert_eq!(status(ASSISTANT, &mine, &mine, there), 403);
        assert_eq!(status(OWNER, &mine, &given, there), 409);
        assert_eq!(status(OWNER, &given, &given, there), 200);
        // It waits to leave with its broker: who manages reads it, and is told why nobody writes.
        let own = listing(BelongsTo::Captor, Some(me));
        let leaving = (false, false, true);
        assert_eq!(status(BROKER, &own, &own, leaving), 404);
        assert_eq!(status(BROKER, &taken, &taken, leaving), 404);
        assert_eq!(status(OWNER, &taken, &taken, leaving), 409);

        let alone = actor(agency, OWNER);
        let writer = Writer {
            actor: &alone,
            listing: None,
        };
        let held = |listing, is_closed| HeldListing {
            listing,
            is_removed: is_closed,
            is_anonymized: is_closed,
            is_leaving: false,
        };
        assert!(writer.check(held(None, true)).is_ok());
        assert!(writer.check(held(mine.as_ref(), false)).is_err());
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
            ("reading manager", READING_MANAGER, [all; 5], [false; 5]),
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
            let writes = permissions.contains(&WRITE);
            assert_eq!(edits, sees.map(|it| writes && it == all), "{role}");
            let change = properties
                .each_ref()
                .map(|it| scope.can_change_captor(it.listing.as_ref().unwrap()));
            let is_owner = role == "owner";
            assert_eq!(
                change,
                [is_owner, is_owner, is_owner, false, false],
                "{role}"
            );
            // The owner and the admins see the own property of a broker, who alone chooses its owners.
            let owners = properties.each_ref().map(|it| scope.can_change_owners(it));
            let [of_agency @ .., _] = edits;
            assert_eq!(owners[..4], of_agency, "{role}");
            assert!(!owners[4], "{role}");
        }
    }

    #[test]
    fn an_emptied_property_is_only_for_who_sees_everything_of_it() {
        let (agency, me) = (Uuid::now_v7(), Uuid::now_v7());
        let colleague = Some(Uuid::now_v7());
        let emptied = |captor| PropertyRecord {
            anonymized_at: Some(OffsetDateTime::UNIX_EPOCH),
            ..property(agency, me, listing(BelongsTo::Agency, captor))
        };
        let access = |permissions, captor| {
            let scope = Scope::from(&actor(agency, permissions).in_agency(me));
            scope.access(&emptied(captor))
        };
        assert_eq!(access(OWNER, colleague), Some(Access::Everything));
        assert_eq!(access(BROKER, Some(me)), Some(Access::Everything));
        for permissions in [BROKER, ASSISTANT] {
            assert_eq!(access(permissions, colleague), None);
        }
    }

    #[test]
    fn a_property_that_waits_to_leave_is_only_read_and_only_by_who_manages() {
        let (agency, me) = (Uuid::now_v7(), Uuid::now_v7());
        let leaving = |captor| PropertyRecord {
            is_leaving: true,
            ..property(agency, me, listing(BelongsTo::Captor, Some(captor)))
        };
        for (permissions, expected) in [
            (OWNER, Some(Access::Everything)),
            (BROKER, None),
            (ASSISTANT, None),
        ] {
            let scope = Scope::from(&actor(agency, permissions).in_agency(me));
            for property in [leaving(me), leaving(Uuid::now_v7())] {
                assert_eq!(scope.access(&property), expected);
                assert!(!scope.can_edit(&property) && !scope.can_remove(me, &property));
            }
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
