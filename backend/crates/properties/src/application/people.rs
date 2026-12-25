use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ports::{OwnerDirectory, UnseenPerson};
use super::repositories::traits::OwnerRepository;

const STAYS: &str =
    "Há outra pessoa aqui que você não pode tirar. Fale com o titular ou um administrador.";

/// Who enters a record of a property now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entering {
    pub seen: Vec<Uuid>,
    /// Owners of the property that the actor does not see, sent by their reference.
    pub referred: Vec<Uuid>,
}

impl Entering {
    pub fn ids(&self) -> Vec<Uuid> {
        [self.seen.as_slice(), &self.referred].concat()
    }
}

/// The people a property already names and the actor does not see, who are sent back by a reference in
/// place of the id. Nobody in an individual account, which sees all of its customers.
#[derive(Default)]
pub struct PropertyPeople {
    owner_ids: Vec<Uuid>,
    /// Each one with an id of nobody, which takes the place of theirs.
    unseen: Vec<(UnseenPerson, Uuid)>,
}

impl PropertyPeople {
    /// `named` are the ones of the record that is written, who may not be owners any more.
    pub async fn read(
        actor: &Actor,
        property_id: Uuid,
        owner_repository: &dyn OwnerRepository,
        owner_directory: &dyn OwnerDirectory,
        named: &[Uuid],
    ) -> Result<Self, UseCaseError> {
        if actor.agency_member_id().is_none() {
            return Ok(Self::default());
        }
        let owner_ids = owner_repository
            .list_ids(actor.workspace_id(), property_id)
            .await?;
        let mut ids = [owner_ids.as_slice(), named].concat();
        ids.sort_unstable();
        ids.dedup();
        let unseen = owner_directory.list_unseen(actor, property_id, &ids);
        let unseen = unseen.await?.into_iter();
        Ok(Self {
            owner_ids,
            unseen: unseen.map(|person| (person, Uuid::now_v7())).collect(),
        })
    }

    /// The ids of a list, where a reference is of who is `there` already or, when it `takes_owners`, of an
    /// owner. Another one goes on and finds nobody, and so does the id of who the actor does not see, so
    /// that both are refused as an invented one. Who is not seen is never taken out without a word.
    pub fn ids(
        &self,
        field: &str,
        sent: &[Uuid],
        there: &[Uuid],
        takes_owners: bool,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let fits = |id: &Uuid| there.contains(id) || (takes_owners && self.owner_ids.contains(id));
        let id_of = |sent: &Uuid| {
            for (person, nobody) in &self.unseen {
                if person.id == *sent {
                    return *nobody;
                }
                if person.reference == *sent && fits(&person.id) {
                    return person.id;
                }
            }
            *sent
        };
        let mut ids: Vec<Uuid> = sent.iter().map(id_of).collect();
        for (person, _) in &self.unseen {
            if !there.contains(&person.id) || ids.contains(&person.id) {
                continue;
            }
            if person.is_shown {
                return Err(UseCaseError::validation(field, STAYS));
            }
            // Who left with a broker is not in the answer, so the page cannot send them back.
            ids.push(person.id);
        }
        Ok(ids)
    }

    pub fn entering(&self, ids: Vec<Uuid>) -> Entering {
        let is_unseen = |id: &Uuid| self.unseen.iter().any(|(person, _)| person.id == *id);
        let (referred, seen) = ids.into_iter().partition(is_unseen);
        Entering { seen, referred }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_is_only_of_who_fits_the_list() {
        let [owner, tenant, left, seen, invented] = [(); 5].map(|()| Uuid::now_v7());
        let unseen = |id, is_shown| UnseenPerson {
            id,
            reference: Uuid::now_v7(),
            is_shown,
        };
        let [of_owner, of_tenant, of_left] =
            [(owner, true), (tenant, true), (left, false)].map(|(id, shown)| unseen(id, shown));
        let [by_owner, by_tenant] = [&of_owner, &of_tenant].map(|person| person.reference);
        let people = PropertyPeople {
            owner_ids: vec![owner, seen],
            unseen: [of_owner, of_tenant, of_left]
                .map(|person| (person, Uuid::now_v7()))
                .into(),
        };
        let ids = |sent: &[Uuid], there: &[Uuid], takes_owners| {
            people.ids("tenant_ids", sent, there, takes_owners)
        };
        assert_eq!(ids(&[by_owner, seen], &[], true).unwrap(), [owner, seen]);
        assert_eq!(ids(&[by_owner], &[], false).unwrap(), [by_owner]);
        assert_eq!(ids(&[by_tenant], &[], true).unwrap(), [by_tenant]);
        assert_eq!(ids(&[by_tenant], &[tenant], false).unwrap(), [tenant]);
        assert_eq!(ids(&[invented], &[], true).unwrap(), [invented]);
        // Their own id finds nobody, wherever they are.
        for there in [&[][..], &[owner]] {
            let found = ids(&[owner, by_owner], there, true).unwrap();
            assert!(found[0] != owner && found[1] == owner);
        }
        assert_ne!(ids(&[owner], &[], true).unwrap(), [owner]);

        let refused = ids(&[seen], &[tenant, seen], false).unwrap_err();
        assert_eq!(refused.status().as_u16(), 422);
        assert_eq!(ids(&[seen], &[left, seen], false).unwrap(), [seen, left]);

        let entering = people.entering(vec![seen, owner, invented]);
        assert_eq!(entering.seen, [seen, invented]);
        assert_eq!(entering.referred, [owner]);
        assert_eq!(entering.ids(), [seen, invented, owner]);
    }
}
