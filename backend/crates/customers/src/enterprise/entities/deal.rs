use std::collections::HashSet;
use std::fmt;

use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use crate::enterprise::entities::HistoryChange;
use crate::enterprise::value_objects::text::{self, SHORT, TITLE};
use crate::enterprise::value_objects::{Fee, LossReason, PartyRole, PropertyUse};

const MAX_DESCRIPTION: usize = 10_000;
const MAX_PARTIES_PER_ROLE: usize = 20;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Property {
    /// The registered property these fields were copied from.
    pub id: Option<Uuid>,
    /// The registered development they were copied from. Never together with `id`.
    pub development_id: Option<Uuid>,
    /// Only with `development_id`.
    pub floor_plan_id: Option<Uuid>,
    /// Only with `floor_plan_id`. Its number is copied nowhere.
    pub unit_id: Option<Uuid>,
    pub title: Option<String>,
    pub development: Option<String>,
    pub floor_plan: Option<String>,
    pub property_use: Option<PropertyUse>,
    pub property_type: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DealParty {
    pub contact_id: Uuid,
    pub role: PartyRole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closing {
    pub id: Uuid,
    pub closed_on: Date,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DealEnding {
    Closed(Closing),
    Lost(LossReason),
}

#[derive(Clone, PartialEq, Eq)]
pub struct DealData {
    pub stage_id: Uuid,
    pub position: i64,
    pub property: Property,
    pub value_cents: Option<i64>,
    pub fee: Option<Fee>,
    pub contract_url: Option<String>,
    pub ending: Option<DealEnding>,
    pub description: Option<String>,
    pub due_on: Option<Date>,
    pub assignees: Vec<Uuid>,
    pub parties: Vec<DealParty>,
    pub external_reference: Option<String>,
}

impl DealData {
    fn validated(self) -> Result<Self, UseCaseError> {
        check_parties(&self.parties)?;
        let mut seen = HashSet::new();
        let mut assignees = self.assignees;
        assignees.retain(|user_id| seen.insert(*user_id));
        Ok(Self {
            property: Property {
                title: text::line("property_title", self.property.title, TITLE)?,
                development: text::line("development", self.property.development, SHORT)?,
                floor_plan: text::line("floor_plan", self.property.floor_plan, SHORT)?,
                property_type: text::line("property_type", self.property.property_type, SHORT)?,
                property_use: self.property.property_use,
                ..self.property
            },
            value_cents: text::cents("value_cents", self.value_cents)?,
            fee: match self.fee {
                Some(Fee::Amount(cents)) => text::cents("fee", Some(cents))?.map(Fee::Amount),
                fee => fee,
            },
            contract_url: text::https_url("contract_url", self.contract_url)?,
            description: text::paragraph("description", self.description, MAX_DESCRIPTION)?,
            external_reference: text::key("external_reference", self.external_reference, SHORT)?,
            assignees,
            ..self
        })
    }
}

fn check_parties(parties: &[DealParty]) -> Result<(), UseCaseError> {
    let refuse = |message| Err(UseCaseError::validation("parties", message));
    if parties.is_empty() {
        return refuse("O negócio precisa de pelo menos uma pessoa.");
    }
    if PartyRole::ALL.iter().any(|role| {
        parties.iter().filter(|party| party.role == *role).count() > MAX_PARTIES_PER_ROLE
    }) {
        return refuse("Este papel já tem o máximo de pessoas.");
    }
    let repeated = parties.iter().enumerate().any(|(index, party)| {
        parties[..index]
            .iter()
            .any(|other| other.contact_id == party.contact_id)
    });
    if repeated {
        return refuse("Esta pessoa já participa do negócio.");
    }
    Ok(())
}

#[derive(Clone, PartialEq, Eq)]
pub struct Deal {
    id: Uuid,
    workspace_id: Uuid,
    version: i64,
    data: DealData,
}

impl Deal {
    pub fn new(workspace_id: Uuid, data: DealData) -> Result<Self, UseCaseError> {
        Ok(Self {
            id: Uuid::now_v7(),
            workspace_id,
            version: 1,
            data: data.validated()?,
        })
    }

    pub fn restore(id: Uuid, workspace_id: Uuid, version: i64, data: DealData) -> Self {
        Self {
            id,
            workspace_id,
            version,
            data,
        }
    }

    pub fn updated(&self, data: DealData) -> Result<Self, UseCaseError> {
        Ok(Self {
            data: data.validated()?,
            version: self.version + 1,
            ..self.clone()
        })
    }

    pub fn at(&self, position: i64) -> Self {
        let mut placed = self.clone();
        placed.data.position = position;
        placed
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

    pub fn data(&self) -> &DealData {
        &self.data
    }

    pub fn closing(&self) -> Option<Closing> {
        match self.data.ending {
            Some(DealEnding::Closed(closing)) => Some(closing),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn is_lost(&self) -> bool {
        matches!(self.data.ending, Some(DealEnding::Lost(_)))
    }

    pub fn has_locked_changes(&self, after: &DealData) -> bool {
        let agreed = |data: &DealData| {
            (
                data.property.clone(),
                data.value_cents,
                data.fee,
                data.parties.clone(),
            )
        };
        self.closing().is_some() && agreed(&self.data) != agreed(after)
    }

    pub fn with_merged_contact(
        &self,
        kept: Uuid,
        removed: Uuid,
    ) -> Result<Option<Self>, UseCaseError> {
        let is_merged = |party: &DealParty| [kept, removed].contains(&party.contact_id);
        let roles: Vec<PartyRole> = PartyRole::ALL
            .iter()
            .copied()
            .filter(|role| {
                let parties = &self.data.parties;
                parties
                    .iter()
                    .any(|party| is_merged(party) && party.role == *role)
            })
            .collect();
        let sells = roles.contains(&PartyRole::Seller);
        let Some(strongest) = roles
            .first()
            .copied()
            .filter(|_| !sells || roles.len() == 1)
        else {
            return Ok(None);
        };
        let mut parties: Vec<DealParty> = Vec::new();
        for party in &self.data.parties {
            if !is_merged(party) {
                parties.push(*party);
            } else if !parties.iter().any(|party| party.contact_id == kept) {
                parties.push(DealParty {
                    contact_id: kept,
                    role: strongest,
                });
            }
        }
        self.updated(DealData {
            parties,
            ..self.data.clone()
        })
        .map(Some)
    }

    pub fn main_contact_id(&self) -> Option<Uuid> {
        let first = |role| self.data.parties.iter().find(|party| party.role == role);
        first(PartyRole::Buyer)
            .or_else(|| first(PartyRole::Seller))
            .or_else(|| self.data.parties.first())
            .map(|party| party.contact_id)
    }

    pub fn history_since(&self, before: &Deal) -> Vec<HistoryChange> {
        let (old, new) = (&before.data, &self.data);
        let mut changes = Vec::new();
        if old.value_cents != new.value_cents {
            changes.push(HistoryChange::ValueChanged {
                from: old.value_cents,
                to: new.value_cents,
            });
        }
        let assigned = |list: &[Uuid], other: &[Uuid]| -> Vec<Uuid> {
            list.iter()
                .copied()
                .filter(|user_id| !other.contains(user_id))
                .collect()
        };
        changes.extend(
            assigned(&old.assignees, &new.assignees)
                .into_iter()
                .map(|user_id| HistoryChange::AssigneeRemoved { user_id }),
        );
        changes.extend(
            assigned(&new.assignees, &old.assignees)
                .into_iter()
                .map(|user_id| HistoryChange::AssigneeAdded { user_id }),
        );
        let role_in = |parties: &[DealParty], contact_id| {
            parties
                .iter()
                .find(|party| party.contact_id == contact_id)
                .map(|party| party.role)
        };
        for DealParty { contact_id, role } in old.parties.iter().copied() {
            if role_in(&new.parties, contact_id).is_none() {
                changes.push(HistoryChange::PartyRemoved { contact_id, role });
            }
        }
        for DealParty { contact_id, role } in new.parties.iter().copied() {
            match role_in(&old.parties, contact_id) {
                None => changes.push(HistoryChange::PartyAdded { contact_id, role }),
                Some(from) if from != role => changes.push(HistoryChange::PartyRoleChanged {
                    contact_id,
                    from,
                    to: role,
                }),
                Some(_) => {}
            }
        }
        changes
    }
}

impl fmt::Debug for Deal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Deal({}, ..)", self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn party(role: PartyRole) -> DealParty {
        DealParty {
            contact_id: Uuid::now_v7(),
            role,
        }
    }

    fn data(parties: Vec<DealParty>) -> DealData {
        DealData {
            stage_id: Uuid::now_v7(),
            position: 0,
            property: Property::default(),
            value_cents: None,
            fee: None,
            contract_url: None,
            ending: None,
            description: None,
            due_on: None,
            assignees: Vec::new(),
            parties,
            external_reference: None,
        }
    }

    fn deal(parties: Vec<DealParty>) -> Result<Deal, UseCaseError> {
        Deal::new(Uuid::now_v7(), data(parties))
    }

    #[test]
    fn a_deal_has_one_to_twenty_people_per_role_and_each_person_once() {
        let twenty = |role| (0..20).map(|_| party(role)).collect::<Vec<_>>();
        let full = [twenty(PartyRole::Buyer), twenty(PartyRole::Seller)].concat();
        assert!(deal(full.clone()).is_ok());

        let repeated = party(PartyRole::Buyer);
        let other_role = DealParty {
            role: PartyRole::Seller,
            ..repeated
        };
        for parties in [
            Vec::new(),
            [full, vec![party(PartyRole::Buyer)]].concat(),
            vec![repeated, other_role],
        ] {
            let error = deal(parties).unwrap_err();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some("parties"));
        }
    }

    #[test]
    fn the_main_customer_is_the_first_buyer_then_the_first_seller() {
        let [co_buyer, seller, buyer] =
            [PartyRole::CoBuyer, PartyRole::Seller, PartyRole::Buyer].map(party);
        for (parties, main) in [
            (
                vec![co_buyer, seller, buyer, party(PartyRole::Buyer)],
                buyer,
            ),
            (vec![co_buyer, seller, party(PartyRole::Seller)], seller),
            (vec![co_buyer], co_buyer),
        ] {
            let deal = deal(parties).unwrap();
            assert_eq!(deal.main_contact_id(), Some(main.contact_id));
        }
    }

    #[test]
    fn the_history_lists_exactly_what_changed() {
        let [stays, leaves, changes, enters] = [PartyRole::Buyer; 4].map(party);
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let before = deal(vec![stays, leaves, changes]).unwrap();
        let before = before
            .updated(DealData {
                assignees: vec![ana, ana],
                value_cents: Some(100),
                ..before.data().clone()
            })
            .unwrap();
        assert_eq!(before.data().assignees, [ana]);
        let seller = DealParty {
            role: PartyRole::Seller,
            ..changes
        };

        let after = before
            .updated(DealData {
                assignees: vec![bia],
                value_cents: None,
                parties: vec![enters, seller, stays],
                description: Some("Texto".into()),
                ..before.data().clone()
            })
            .unwrap();

        assert_eq!(
            after.history_since(&before),
            [
                HistoryChange::ValueChanged {
                    from: Some(100),
                    to: None
                },
                HistoryChange::AssigneeRemoved { user_id: ana },
                HistoryChange::AssigneeAdded { user_id: bia },
                HistoryChange::PartyRemoved {
                    contact_id: leaves.contact_id,
                    role: PartyRole::Buyer
                },
                HistoryChange::PartyAdded {
                    contact_id: enters.contact_id,
                    role: PartyRole::Buyer
                },
                HistoryChange::PartyRoleChanged {
                    contact_id: changes.contact_id,
                    from: PartyRole::Buyer,
                    to: PartyRole::Seller
                },
            ]
        );
        assert_eq!(after.history_since(&after), []);
    }

    #[test]
    fn invalid_values_return_422_on_their_field() {
        let long = || Some("a".repeat(TITLE + 1));
        let base = || data(vec![party(PartyRole::Buyer)]);
        for (field, data) in [
            (
                "value_cents",
                DealData {
                    value_cents: Some(-1),
                    ..base()
                },
            ),
            (
                "property_title",
                DealData {
                    property: Property {
                        title: long(),
                        ..Property::default()
                    },
                    ..base()
                },
            ),
            (
                "description",
                DealData {
                    description: Some("a".repeat(MAX_DESCRIPTION + 1)),
                    ..base()
                },
            ),
        ] {
            let error = Deal::new(Uuid::now_v7(), data).unwrap_err();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }

    #[test]
    fn a_merge_leaves_one_party_with_the_strongest_role_and_refuses_both_sides() {
        use PartyRole::{Buyer, CoBuyer, Seller};
        let [kept, removed, other] = [Buyer; 3].map(party);
        let of = |party: DealParty, role| DealParty { role, ..party };
        for (parties, expected) in [
            (
                vec![of(removed, CoBuyer), other, of(kept, Buyer)],
                Some(vec![of(kept, Buyer), other]),
            ),
            (
                vec![of(kept, CoBuyer), of(removed, Buyer)],
                Some(vec![of(kept, Buyer)]),
            ),
            (vec![of(removed, Seller)], Some(vec![of(kept, Seller)])),
            (vec![of(removed, Seller), of(kept, CoBuyer)], None),
        ] {
            let before = deal(parties).unwrap();
            let after = before
                .with_merged_contact(kept.contact_id, removed.contact_id)
                .unwrap();
            assert_eq!(after.map(|deal| deal.data().parties.clone()), expected);
        }
    }
}
