use async_trait::async_trait;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::enterprise::entities::PropertySearch;
use crate::enterprise::value_objects::{PropertyUse, SearchedCategory};

/// What a deal copies from a registered property, and how the deal shows the link.
#[derive(Clone, PartialEq, Eq)]
pub struct RegisteredProperty {
    pub id: Uuid,
    pub version: i64,
    pub code: String,
    pub is_removed: bool,
    /// Its owner was anonymized and it was emptied: a deal keeps its link to it, but none is made.
    pub is_anonymized: bool,
    /// Waits to leave the agency with its broker: a deal keeps its link to it, but none is made.
    pub is_leaving: bool,
    pub is_for_sale: bool,
    pub title: String,
    pub property_use: Option<PropertyUse>,
    pub property_type: String,
    pub sale_price_cents: Option<i64>,
    /// Only to say whether one of them is in the deal. `None` for a reader who does not see them.
    pub owner_ids: Option<Vec<Uuid>>,
    /// The member who captured it. `None` in an individual account.
    pub captor_member_id: Option<Uuid>,
}

impl RegisteredProperty {
    /// By what the reader is to the property, and never by an owner hidden from them, which would tell that there is one.
    pub fn lacks_owner_in(&self, contacts: &[Uuid]) -> Option<bool> {
        let owners = self.owner_ids.as_ref()?;
        Some(!owners.is_empty() && !owners.iter().any(|owner| contacts.contains(owner)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::registered_property;

    #[test]
    fn who_does_not_see_the_owners_is_told_nothing_of_them() {
        let [rui, lia] = [Uuid::now_v7(), Uuid::now_v7()];
        for (owner_ids, expected) in [
            (None, None),
            (Some(vec![]), Some(false)),
            (Some(vec![rui]), Some(true)),
            (Some(vec![rui, lia]), Some(false)),
        ] {
            let property = RegisteredProperty {
                owner_ids,
                ..registered_property()
            };
            assert_eq!(property.lacks_owner_in(&[lia]), expected);
        }
    }
}

/// What a deal copies from a development, and how the deal shows the link.
#[derive(Clone, PartialEq, Eq)]
pub struct RegisteredDevelopment {
    pub id: Uuid,
    pub version: i64,
    /// Of its floor plans and price lists.
    pub catalog_version: i64,
    pub is_removed: bool,
    pub name: String,
    pub developer_name: String,
    pub property_use: Option<PropertyUse>,
    pub property_type: String,
    /// The one that was asked for, when it is of this development.
    pub floor_plan: Option<RegisteredFloorPlan>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RegisteredFloorPlan {
    pub id: Uuid,
    pub version: i64,
    pub is_removed: bool,
    pub name: String,
    pub property_use: Option<PropertyUse>,
    pub property_type: String,
    pub price: Option<ListedPrice>,
}

/// Of the units, only what linking one asks: the deal does not copy its number (ADR 0004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisteredUnit {
    pub floor_plan_id: Uuid,
    /// Its own, which wins over the one of the floor plan.
    pub price_cents: Option<i64>,
}

/// In the last price list that started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListedPrice {
    pub price_cents: i64,
    pub is_in_force: bool,
    /// The last day, which still counts.
    pub ends_on: Option<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FloorPlanLink {
    pub id: Uuid,
    pub is_removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyName {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub is_removed: bool,
}

/// What the search of a customer is compared with: nothing that the overview of the property does not show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyOffer {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub is_available: bool,
    pub is_for_sale: bool,
    pub is_for_rent: bool,
    pub category: SearchedCategory,
    pub state: String,
    pub city: String,
    pub district: String,
    pub bedrooms: Option<i16>,
    pub sale_price_cents: Option<i64>,
    pub rent_cents: Option<i64>,
}

#[async_trait]
pub trait PropertyDirectory: Send + Sync {
    /// False while the properties are turned off for the account of this person.
    fn has_properties(&self, actor: &Actor) -> bool;

    /// None for one that was removed or that the person does not see even in the overview.
    async fn offer(&self, actor: &Actor, id: Uuid) -> Result<Option<PropertyOffer>, UseCaseError>;

    /// The available ones that the person sees at least in the overview and that satisfy every field filled in
    /// `search`, the last changed first, and how many they are. The caller has checked that something is filled.
    async fn wanted(
        &self,
        actor: &Actor,
        search: &PropertySearch,
        page: PageRequest,
    ) -> Result<(Vec<PropertyOffer>, u64), UseCaseError>;

    /// Removed ones too, and only the ones that the person sees whole now.
    async fn names(&self, actor: &Actor, ids: &[Uuid]) -> Result<Vec<PropertyName>, UseCaseError>;

    /// The same of every one that `find` answers to this person, also the ones they see only in the overview.
    async fn overviewed(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<PropertyName>, UseCaseError>;

    /// Removed ones too. None when it is of another account, properties are turned off or the person does not see it.
    async fn find(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<Option<RegisteredProperty>, UseCaseError>;

    /// False while developments are turned off.
    fn has_developments(&self) -> bool;

    /// A removed one too. None when it is of another account or developments are turned off.
    async fn find_development(
        &self,
        actor: &Actor,
        id: Uuid,
        floor_plan_id: Option<Uuid>,
    ) -> Result<Option<RegisteredDevelopment>, UseCaseError>;

    /// Removed ones too, but not the ones of a removed development.
    async fn list_floor_plans(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<FloorPlanLink>, UseCaseError>;

    /// False while units are turned off.
    fn has_units(&self) -> bool;

    /// None when it was removed, is of another development or account, or units are turned off.
    async fn find_unit(
        &self,
        actor: &Actor,
        development_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RegisteredUnit>, UseCaseError>;
}
