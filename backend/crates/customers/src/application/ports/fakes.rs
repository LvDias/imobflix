use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    FloorPlanLink, Limit, Limits, LiveAccount, Member, MemberDirectory, PasswordCheck,
    PropertyDirectory, PropertyName, PropertyOffer, RegisteredDevelopment, RegisteredFloorPlan,
    RegisteredProperty, RegisteredUnit,
};
use crate::application::repositories::traits::DevelopmentCopied;
use crate::enterprise::entities::PropertySearch;
use crate::infra::database::PropertyLock;

pub const PASSWORD: &str = "senha inventada";

pub struct FakePasswordCheck;

#[async_trait]
impl PasswordCheck for FakePasswordCheck {
    async fn check(&self, _: Uuid, password: &str, _: &str) -> Result<(), UseCaseError> {
        if password == PASSWORD {
            Ok(())
        } else {
            Err(UseCaseError::validation(
                "current_password",
                "Senha incorreta.",
            ))
        }
    }
}

#[derive(Default)]
pub struct InMemoryLimits {
    hits: Mutex<Vec<(&'static str, String)>>,
}

#[async_trait]
impl Limits for InMemoryLimits {
    async fn reserve(&self, limits: &[(Limit, &str)]) -> Result<(), UseCaseError> {
        let mut hits = self.hits.lock().unwrap();
        for (limit, subject) in limits {
            let used = hits
                .iter()
                .filter(|(scope, by)| *scope == limit.scope && by == subject)
                .count();
            if used >= limit.max {
                return Err(UseCaseError::RateLimited {
                    retry_after: limit.window,
                });
            }
        }
        hits.extend(
            limits
                .iter()
                .map(|(limit, subject)| (limit.scope, subject.to_string())),
        );
        Ok(())
    }
}

#[derive(Default)]
pub struct InMemoryMemberDirectory {
    members: Vec<(Uuid, Member)>,
    public_name: Option<String>,
    accounts_read: AtomicUsize,
    suspended: Option<Uuid>,
}

impl InMemoryMemberDirectory {
    pub fn with(mut self, workspace_id: Uuid, member: Member) -> Self {
        self.members.push((workspace_id, member));
        self
    }

    pub fn known_as(name: Option<&str>) -> Self {
        Self {
            public_name: name.map(String::from),
            ..Self::default()
        }
    }

    pub fn suspended(workspace_id: Uuid) -> Self {
        Self {
            suspended: Some(workspace_id),
            ..Self::default()
        }
    }

    /// How many times an individual account was asked for.
    pub fn accounts_read(&self) -> usize {
        self.accounts_read.load(Ordering::Relaxed)
    }
}

#[async_trait]
impl MemberDirectory for InMemoryMemberDirectory {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError> {
        Ok(self
            .members
            .iter()
            .filter(|(workspace, _)| *workspace == workspace_id)
            .map(|(_, member)| member.clone())
            .collect())
    }

    async fn is_suspended(&self, workspace_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.suspended == Some(workspace_id))
    }

    async fn live_accounts_of(&self, _: Uuid) -> Result<Vec<LiveAccount>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn public_name(&self, _workspace_id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(self.public_name.clone())
    }

    async fn accepted_hold_days(&self, _: Uuid, _: Uuid) -> Result<Option<i64>, UseCaseError> {
        Ok(Some(90))
    }

    async fn individual_account_of(&self, user_id: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        self.accounts_read.fetch_add(1, Ordering::Relaxed);
        let mut members = self.members.iter();
        let own = members.find(|(_, member)| {
            member.user_id == user_id && member.is_owner && !member.is_in_agency
        });
        Ok(own.map(|(workspace_id, _)| *workspace_id))
    }

    async fn individual_account_since(
        &self,
        user_id: Uuid,
    ) -> Result<Option<OffsetDateTime>, UseCaseError> {
        let account = self.individual_account_of(user_id).await?;
        Ok(account.map(|_| OffsetDateTime::UNIX_EPOCH))
    }

    async fn accepted_names(
        &self,
        memberships: &[(Uuid, Uuid)],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let name = |(_, member_id): &(Uuid, Uuid)| (*member_id, "Imobiliária Inventada".to_owned());
        Ok(memberships.iter().map(name).collect())
    }
}

#[tokio::test]
async fn members_of_another_workspace_are_absent() {
    let workspace_id = Uuid::now_v7();
    let ana = Member {
        id: Uuid::now_v7(),
        user_id: Uuid::now_v7(),
        name: "Ana Inventada".into(),
        is_owner: true,
        is_active: true,
        is_in_agency: false,
        sees_all_customers: true,
    };
    let directory = InMemoryMemberDirectory::default().with(workspace_id, ana.clone());

    assert_eq!(directory.list(workspace_id).await.unwrap(), [ana]);
    assert_eq!(directory.list(Uuid::now_v7()).await.unwrap(), []);
}

#[derive(Default)]
pub struct InMemoryPropertyDirectory {
    properties: Vec<(Uuid, RegisteredProperty)>,
    offers: Vec<(Uuid, PropertyOffer)>,
    /// With every floor plan of each one. None while they are turned off.
    developments: Option<Vec<InMemoryDevelopment>>,
    /// With the id of each one. None while they are turned off.
    units: Option<Vec<(Uuid, RegisteredUnit)>>,
}

type InMemoryDevelopment = (Uuid, RegisteredDevelopment, Vec<RegisteredFloorPlan>);

impl InMemoryPropertyDirectory {
    pub fn with(mut self, workspace_id: Uuid, property: RegisteredProperty) -> Self {
        self.properties.push((workspace_id, property));
        self
    }

    pub fn with_offer(mut self, workspace_id: Uuid, offer: PropertyOffer) -> Self {
        self.offers.push((workspace_id, offer));
        self
    }

    pub fn with_development(
        mut self,
        workspace_id: Uuid,
        development: RegisteredDevelopment,
        floor_plans: Vec<RegisteredFloorPlan>,
    ) -> Self {
        let developments = self.developments.get_or_insert_default();
        developments.push((workspace_id, development, floor_plans));
        self
    }

    pub fn with_unit(mut self, id: Uuid, unit: RegisteredUnit) -> Self {
        self.units.get_or_insert_default().push((id, unit));
        self
    }

    fn developments(&self) -> impl Iterator<Item = &InMemoryDevelopment> {
        self.developments.iter().flatten()
    }
}

#[async_trait]
impl PropertyDirectory for InMemoryPropertyDirectory {
    fn has_properties(&self, _: &Actor) -> bool {
        true
    }

    async fn offer(&self, actor: &Actor, id: Uuid) -> Result<Option<PropertyOffer>, UseCaseError> {
        let mut offers = self.offers.iter();
        let found = offers.find(|(of, offer)| *of == actor.workspace_id() && offer.id == id);
        Ok(found.map(|(_, offer)| offer.clone()))
    }

    /// Every one of the account: the comparison is in SQL, and its tests are of the database.
    async fn wanted(
        &self,
        actor: &Actor,
        _: &PropertySearch,
        _: PageRequest,
    ) -> Result<(Vec<PropertyOffer>, u64), UseCaseError> {
        let offers = self.offers.iter();
        let found: Vec<_> = offers
            .filter(|(of, _)| *of == actor.workspace_id())
            .map(|(_, offer)| offer.clone())
            .collect();
        let total = found.len() as u64;
        Ok((found, total))
    }

    async fn names(&self, actor: &Actor, ids: &[Uuid]) -> Result<Vec<PropertyName>, UseCaseError> {
        let named = self
            .properties
            .iter()
            .filter(|(of, property)| *of == actor.workspace_id() && ids.contains(&property.id))
            .map(|(_, property)| PropertyName {
                id: property.id,
                code: property.code.clone(),
                title: property.title.clone(),
                is_removed: property.is_removed,
            });
        Ok(named.collect())
    }

    async fn overviewed(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<PropertyName>, UseCaseError> {
        self.names(actor, ids).await
    }

    async fn find(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<Option<RegisteredProperty>, UseCaseError> {
        let found = self
            .properties
            .iter()
            .find(|(workspace_id, property)| {
                *workspace_id == actor.workspace_id() && property.id == id
            })
            .map(|(_, property)| property.clone());
        Ok(found)
    }

    fn has_developments(&self) -> bool {
        self.developments.is_some()
    }

    async fn find_development(
        &self,
        actor: &Actor,
        id: Uuid,
        floor_plan_id: Option<Uuid>,
    ) -> Result<Option<RegisteredDevelopment>, UseCaseError> {
        let found = self
            .developments()
            .find(|(of, one, _)| *of == actor.workspace_id() && one.id == id)
            .map(|(_, one, plans)| RegisteredDevelopment {
                floor_plan: plans
                    .iter()
                    .find(|plan| Some(plan.id) == floor_plan_id)
                    .cloned(),
                ..one.clone()
            });
        Ok(found)
    }

    async fn list_floor_plans(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<FloorPlanLink>, UseCaseError> {
        let plans = self
            .developments()
            .filter(|(of, one, _)| *of == actor.workspace_id() && !one.is_removed)
            .flat_map(|(_, _, plans)| plans)
            .filter(|plan| ids.contains(&plan.id))
            .map(|plan| FloorPlanLink {
                id: plan.id,
                is_removed: plan.is_removed,
            });
        Ok(plans.collect())
    }

    fn has_units(&self) -> bool {
        self.units.is_some()
    }

    async fn find_unit(
        &self,
        actor: &Actor,
        development_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RegisteredUnit>, UseCaseError> {
        let mut developments = self.developments();
        let plans = developments
            .find(|(of, one, _)| *of == actor.workspace_id() && one.id == development_id)
            .map(|(_, _, plans)| plans);
        let is_of = |unit: &RegisteredUnit| {
            plans.is_some_and(|plans| plans.iter().any(|plan| plan.id == unit.floor_plan_id))
        };
        let mut units = self.units.iter().flatten();
        let found = units.find(|(unit_id, unit)| *unit_id == id && is_of(unit));
        Ok(found.map(|(_, unit)| *unit))
    }
}

#[async_trait]
impl PropertyLock for InMemoryPropertyDirectory {
    async fn hold(
        &self,
        _: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
        version: i64,
    ) -> Result<(), UseCaseError> {
        let is_same = self.properties.iter().any(|(of, property)| {
            *of == workspace_id && property.id == id && property.version == version
        });
        if is_same {
            Ok(())
        } else {
            Err(UseCaseError::Conflict("property".into()))
        }
    }

    async fn hold_development(
        &self,
        _: &mut PgConnection,
        workspace_id: Uuid,
        copied: DevelopmentCopied,
    ) -> Result<(), UseCaseError> {
        let is_same = self.developments().any(|(of, one, _)| {
            *of == workspace_id && one.id == copied.id && one.version == copied.version
        });
        if is_same {
            Ok(())
        } else {
            Err(UseCaseError::Conflict("development".into()))
        }
    }

    async fn owners(
        &self,
        _: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let found = self
            .properties
            .iter()
            .find(|(of, property)| *of == workspace_id && property.id == id);
        Ok(found.map_or_else(Vec::new, |(_, property)| {
            property.owner_ids.clone().unwrap_or_default()
        }))
    }

    async fn hold_owners(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        self.owners(conn, workspace_id, id).await
    }
}
