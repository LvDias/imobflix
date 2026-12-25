use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::in_memory_property_repository::paged;
use crate::application::repositories::traits::{
    DevelopmentChange, DevelopmentEvent, DevelopmentFilter, DevelopmentRepository, FloorPlanChange,
    FloorPlanRepository, RemovedDevelopment, SameName, StatePlaces, StoredDevelopment,
};
use crate::enterprise::entities::{
    Developer, Development, DevelopmentRecord, FloorPlan, PricedPlan,
};
use crate::enterprise::value_objects::DevelopmentEventKind;

struct PlanRow {
    action_id: Uuid,
    member_id: Uuid,
    floor_plan: FloorPlan,
    is_removed: bool,
}

struct Row {
    action_id: Uuid,
    developer_id: Uuid,
    development: Development,
    plans: Vec<PlanRow>,
    removed: Option<(OffsetDateTime, Uuid)>,
    /// With the floor plan, whose name is read when it is shown.
    history: Vec<(DevelopmentEvent, Option<Uuid>)>,
    at: OffsetDateTime,
}

#[derive(Default)]
struct State {
    rows: Vec<Row>,
    developers: Vec<Developer>,
    events: Vec<OutboxEvent>,
}

#[derive(Default)]
pub struct InMemoryDevelopmentRepository {
    state: Mutex<State>,
}

/// The accents stay, unlike in the database.
fn key(text: &str) -> String {
    text.to_lowercase()
}

impl Row {
    fn id(&self) -> Uuid {
        self.development.record().id
    }

    fn record(&mut self, kind: DevelopmentEventKind, member_id: Uuid) -> &mut DevelopmentEvent {
        let event = DevelopmentEvent {
            kind,
            sections: Vec::new(),
            floor_plan_name: None,
            price_list_starts_on: None,
            changed_by_member_id: member_id,
            changed_at: clock::now(),
        };
        self.history.push((event, None));
        &mut self.history.last_mut().unwrap().0
    }

    fn change_catalog(&mut self) {
        let record = self.development.record();
        self.development = Development::restore(DevelopmentRecord {
            catalog_version: record.catalog_version + 1,
            ..record.clone()
        });
    }
}

impl State {
    fn of(&self, workspace_id: Uuid, is_removed: bool) -> impl Iterator<Item = &Row> {
        self.rows.iter().rev().filter(move |row| {
            row.development.record().workspace_id == workspace_id
                && row.removed.is_some() == is_removed
        })
    }

    fn developer(&self, workspace_id: Uuid, id: Uuid) -> Option<Developer> {
        let used = self.of(workspace_id, false);
        let developments_count = used.filter(|row| row.developer_id == id).count() as i64;
        let mut developers = self.developers.iter();
        let found = developers.find(|one| one.id == id && one.workspace_id == workspace_id)?;
        Some(Developer {
            developments_count,
            ..found.clone()
        })
    }

    fn named(&self, workspace_id: Uuid, name: &str) -> Option<&Developer> {
        let mut developers = self.developers.iter();
        developers.find(|one| one.workspace_id == workspace_id && key(&one.name) == key(name))
    }

    fn choose(&mut self, workspace_id: Uuid, name: &str) -> Uuid {
        if let Some(known) = self.named(workspace_id, name) {
            return known.id;
        }
        let id = Uuid::now_v7();
        self.developers.push(Developer {
            id,
            workspace_id,
            version: 1,
            name: name.into(),
            developments_count: 0,
        });
        id
    }

    fn shown(&self, row: &Row) -> Development {
        let workspace_id = row.development.record().workspace_id;
        let developer = self.developer(workspace_id, row.developer_id).unwrap();
        row.development.clone().by_developer(developer.name)
    }

    fn stored(&self, row: &Row) -> StoredDevelopment {
        let workspace_id = row.development.record().workspace_id;
        let plans = row.plans.iter().filter(|plan| !plan.is_removed);
        StoredDevelopment {
            development: self.shown(row),
            developer: self.developer(workspace_id, row.developer_id).unwrap(),
            price_list: None,
            next_price_list: None,
            price_lists_count: 0,
            floor_plans: plans
                .map(|plan| PricedPlan {
                    floor_plan: plan.floor_plan.clone(),
                    price: None,
                })
                .collect(),
            created_at: row.at,
            updated_at: row.at,
        }
    }

    fn row(&mut self, id: Uuid) -> Option<&mut Row> {
        self.rows.iter_mut().find(|row| row.id() == id)
    }
}

impl InMemoryDevelopmentRepository {
    pub fn events(&self) -> Vec<OutboxEvent> {
        self.state.lock().unwrap().events.clone()
    }
}

#[async_trait]
impl DevelopmentRepository for InMemoryDevelopmentRepository {
    async fn find_action(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let mut rows = state.rows.iter().map(|row| (row, row.development.record()));
        let found =
            rows.find(|(row, it)| it.workspace_id == workspace_id && row.action_id == action_id);
        match found {
            Some((_, it)) if it.registered_by_member_id != member_id => {
                Err(UseCaseError::NotFound("development"))
            }
            found => Ok(found.map(|(_, it)| it.id)),
        }
    }

    async fn find_same_name(
        &self,
        development: &Development,
    ) -> Result<Option<SameName>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let ours = development.record();
        let mut rows = state.of(ours.workspace_id, false);
        let same = rows.find(|row| {
            let theirs = row.development.data();
            row.id() != ours.id
                && key(&theirs.name) == key(&ours.data.name)
                && theirs.state == ours.data.state
                && key(&theirs.city) == key(&ours.data.city)
        });
        Ok(same.map(|row| {
            let data = state.shown(row).data().clone();
            SameName {
                id: row.id(),
                name: data.name,
                developer_name: data.developer_name,
                district: data.district,
            }
        }))
    }

    async fn find_developer_name(
        &self,
        workspace_id: Uuid,
        name: &str,
    ) -> Result<Option<String>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let known = state.named(workspace_id, name);
        Ok(known.map(|developer| developer.name.clone()))
    }

    async fn register(
        &self,
        development: &Development,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let record = development.record();
        let mut row = Row {
            action_id,
            developer_id: state.choose(record.workspace_id, &record.data.developer_name),
            development: development.clone(),
            plans: Vec::new(),
            removed: None,
            history: Vec::new(),
            at: clock::now(),
        };
        row.record(
            DevelopmentEventKind::Registered,
            record.registered_by_member_id,
        );
        state.rows.push(row);
        state.events.push(audit);
        Ok(record.id)
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        _: Date,
    ) -> Result<Option<StoredDevelopment>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let found = state.of(workspace_id, false).find(|row| row.id() == id);
        Ok(found.map(|row| state.stored(row)))
    }

    async fn find_removed(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Development>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let found = state.of(workspace_id, true).find(|row| row.id() == id);
        Ok(found.map(|row| state.shown(row)))
    }

    async fn save(&self, change: DevelopmentChange) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let before = change.before.record();
        let after = change.after.record();
        let developer_id = state.choose(after.workspace_id, &after.data.developer_name);
        let row = state
            .row(after.id)
            .filter(|row| row.development.record().version == before.version)
            .filter(|row| row.removed.is_some() == (change.kind == DevelopmentEventKind::Restored))
            .ok_or_else(|| UseCaseError::Conflict("development".into()))?;
        let is_removed = change.kind == DevelopmentEventKind::Removed;
        row.removed = is_removed.then_some((clock::now(), change.member_id));
        row.developer_id = developer_id;
        row.development = change.after.clone();
        row.record(change.kind, change.member_id).sections =
            before.data.changed_sections(&after.data);
        state.events.push(change.audit);
        Ok(())
    }

    /// The filter is of the database, and its tests are there.
    async fn list(
        &self,
        workspace_id: Uuid,
        _: &DevelopmentFilter,
        _: Date,
        page: PageRequest,
    ) -> Result<(Vec<StoredDevelopment>, u64), UseCaseError> {
        let state = self.state.lock().unwrap();
        let rows = state.of(workspace_id, false);
        Ok(paged(rows.map(|row| state.stored(row)).collect(), page))
    }

    async fn list_removed(
        &self,
        workspace_id: Uuid,
        only_registered_by: Option<Uuid>,
        page: PageRequest,
    ) -> Result<(Vec<RemovedDevelopment>, u64), UseCaseError> {
        let state = self.state.lock().unwrap();
        let removed = state.of(workspace_id, true).filter_map(|row| {
            let (removed_at, removed_by_member_id) = row.removed?;
            let registered_by = row.development.record().registered_by_member_id;
            let data = state.shown(row).data().clone();
            only_registered_by
                .is_none_or(|id| id == registered_by)
                .then(|| RemovedDevelopment {
                    id: row.id(),
                    name: data.name,
                    developer_name: data.developer_name,
                    city: data.city,
                    district: data.district,
                    removed_at,
                    removed_by_member_id,
                })
        });
        Ok(paged(removed.collect(), page))
    }

    async fn list_places(&self, workspace_id: Uuid) -> Result<Vec<StatePlaces>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let places = state.of(workspace_id, false).map(|row| {
            let data = row.development.data();
            StatePlaces {
                state: data.state.clone(),
                city: data.city.clone(),
                districts: vec![data.district.clone()],
            }
        });
        Ok(places.collect())
    }

    async fn list_history(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<DevelopmentEvent>, u64), UseCaseError> {
        let state = self.state.lock().unwrap();
        let row = state.of(workspace_id, false).find(|row| row.id() == id);
        let events = row.into_iter().flat_map(|row| {
            row.history.iter().rev().map(move |(event, plan_id)| {
                let mut plans = row.plans.iter().map(|plan| plan.floor_plan.record());
                let plan = plans.find(|plan| Some(plan.id) == *plan_id);
                DevelopmentEvent {
                    floor_plan_name: plan.map(|plan| plan.data.name.clone()),
                    ..event.clone()
                }
            })
        });
        Ok(paged(events.collect(), page))
    }

    async fn list_developers(
        &self,
        workspace_id: Uuid,
        text: Option<&str>,
        page: PageRequest,
    ) -> Result<(Vec<Developer>, u64), UseCaseError> {
        let state = self.state.lock().unwrap();
        let developers = state.developers.iter();
        let mut found: Vec<Developer> = developers
            .filter_map(|one| state.developer(workspace_id, one.id))
            .filter(|one| one.developments_count > 0)
            .filter(|one| text.is_none_or(|text| key(&one.name).contains(&key(text))))
            .collect();
        found.sort_by_key(|one| key(&one.name));
        Ok(paged(found, page))
    }

    async fn find_developer(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Developer>, UseCaseError> {
        Ok(self.state.lock().unwrap().developer(workspace_id, id))
    }

    async fn rename_developer(
        &self,
        renamed: &Developer,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let same = state.named(renamed.workspace_id, &renamed.name);
        if same.is_some_and(|same| same.id != renamed.id) {
            return Err(UseCaseError::Refused("Já existe.".into()));
        }
        let mut developers = state.developers.iter_mut();
        let row = developers
            .find(|one| one.id == renamed.id && one.version + 1 == renamed.version)
            .ok_or_else(|| UseCaseError::Conflict("developer".into()))?;
        *row = renamed.clone();
        state.events.push(audit);
        Ok(())
    }
}

#[async_trait]
impl FloorPlanRepository for InMemoryDevelopmentRepository {
    async fn find_action(
        &self,
        development: &Development,
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let row = state.row(development.record().id);
        let mut plans = row.iter().flat_map(|row| &row.plans);
        match plans.find(|plan| plan.action_id == action_id) {
            Some(plan) if plan.member_id != member_id => Err(UseCaseError::NotFound("floor plan")),
            found => Ok(found.map(|plan| plan.floor_plan.record().id)),
        }
    }

    async fn add(
        &self,
        floor_plan: &FloorPlan,
        member_id: Uuid,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let record = floor_plan.record();
        let row = state.row(record.development_id).unwrap();
        let is_taken = row.plans.iter().any(|plan| {
            !plan.is_removed && key(&plan.floor_plan.data().name) == key(&record.data.name)
        });
        if is_taken {
            return Err(UseCaseError::validation("name", "Já existe."));
        }
        row.plans.push(PlanRow {
            action_id,
            member_id,
            floor_plan: floor_plan.clone(),
            is_removed: false,
        });
        row.change_catalog();
        row.record(DevelopmentEventKind::FloorPlanAdded, member_id);
        row.history.last_mut().unwrap().1 = Some(record.id);
        state.events.push(audit);
        Ok(record.id)
    }

    async fn save(&self, change: FloorPlanChange) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let after = change.after.record();
        let is_removed = change.kind == DevelopmentEventKind::FloorPlanRemoved;
        let changed = change.before.data().changed_fields(&after.data);
        let row = state.row(after.development_id).unwrap();
        let mut plans = row.plans.iter_mut();
        let plan = plans
            .find(|plan| plan.floor_plan == change.before && !plan.is_removed)
            .ok_or_else(|| UseCaseError::Conflict("floor plan".into()))?;
        plan.floor_plan = change.after.clone();
        plan.is_removed = is_removed;
        if is_removed || changed.iter().any(|field| *field != "availability") {
            row.change_catalog();
        }
        if is_removed || !changed.is_empty() {
            row.record(change.kind, change.member_id);
            row.history.last_mut().unwrap().1 = Some(after.id);
        }
        state.events.push(change.audit);
        Ok(())
    }
}
