use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::in_memory_property_repository::paged;
use crate::application::repositories::traits::{
    DevelopmentChange, DevelopmentEvent, DevelopmentFilter, DevelopmentRepository, FloorPlanChange,
    FloorPlanRepository, ListedPrice, PriceListChange, PriceListNotice, PriceListRepository,
    PriceListWrite, RemovedDevelopment, SameName, StatePlaces, StoredDevelopment, StoredPriceList,
};
use crate::enterprise::entities::{
    Corrections, Developer, Development, DevelopmentRecord, FloorPlan, Photo, PlanPrice, PriceList,
    PriceListContent, PriceListState, PricedPlan, current_and_next, first_day_taken,
};
use crate::enterprise::value_objects::{Availability, DevelopmentEventKind};

struct PlanRow {
    action_id: Uuid,
    member_id: Uuid,
    floor_plan: FloorPlan,
    is_removed: bool,
}

struct ListRow {
    action_id: Uuid,
    list: PriceList,
    prices: Vec<(Uuid, PlanPrice)>,
    changes: Vec<PriceListChange>,
}

struct Row {
    action_id: Uuid,
    developer_id: Uuid,
    development: Development,
    plans: Vec<PlanRow>,
    lists: Vec<ListRow>,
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

    fn current_id(&self, today: Date) -> Option<Uuid> {
        let lists = self.lists.iter().map(|row| row.list.clone());
        current_and_next(lists, today).0.map(|list| list.id)
    }

    fn plan(&self, id: Uuid) -> Option<&PlanRow> {
        let mut plans = self.plans.iter();
        plans.find(|plan| plan.floor_plan.record().id == id)
    }

    fn check(&self, write: &PriceListWrite) -> Result<(), UseCaseError> {
        match self.development.record().catalog_version == write.catalog_version {
            true => Ok(()),
            false => Err(UseCaseError::Conflict("price list".into())),
        }
    }

    fn check_content(&self, id: Uuid, content: &PriceListContent) -> Result<(), UseCaseError> {
        let is_known = |id: &Uuid| self.plan(*id).is_some_and(|plan| !plan.is_removed);
        if !content.prices.iter().all(|(id, _)| is_known(id)) {
            return Err(UseCaseError::validation("prices", "Não é daqui."));
        }
        let starts_on = content.days.starts_on;
        let mut others = self.lists.iter().filter(|row| row.list.id != id);
        match others.any(|row| row.list.starts_on == starts_on) {
            true => Err(first_day_taken(starts_on)),
            false => Ok(()),
        }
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

    fn stored(&self, row: &Row, today: Date) -> StoredDevelopment {
        let workspace_id = row.development.record().workspace_id;
        let plans = row.plans.iter().filter(|plan| !plan.is_removed);
        let lists = row.lists.iter().map(|row| row.list.clone());
        let (price_list, next_price_list) = current_and_next(lists, today);
        let current_id = price_list.as_ref().map(|list| list.id);
        let mut lists = row.lists.iter();
        let current = lists.find(|row| Some(row.list.id) == current_id);
        let price = |id: Uuid| {
            let mut prices = current?.prices.iter();
            prices
                .find(|(plan, _)| *plan == id)
                .map(|(_, price)| *price)
        };
        StoredDevelopment {
            development: self.shown(row),
            developer: self.developer(workspace_id, row.developer_id).unwrap(),
            price_list,
            next_price_list,
            price_lists_count: row.lists.len() as i64,
            photos_count: 0,
            floor_plans: plans
                .map(|plan| PricedPlan {
                    floor_plan: plan.floor_plan.clone(),
                    price: price(plan.floor_plan.record().id),
                    photos_count: 0,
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
            lists: Vec::new(),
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
        today: Date,
    ) -> Result<Option<StoredDevelopment>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let found = state.of(workspace_id, false).find(|row| row.id() == id);
        Ok(found.map(|row| state.stored(row, today)))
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
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<StoredDevelopment>, u64), UseCaseError> {
        let state = self.state.lock().unwrap();
        let rows = state.of(workspace_id, false);
        Ok(paged(
            rows.map(|row| state.stored(row, today)).collect(),
            page,
        ))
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

    async fn save(&self, change: FloorPlanChange) -> Result<Vec<Photo>, UseCaseError> {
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
        Ok(Vec::new())
    }
}

/// Which prices of removed floor plans are shown or kept is of the database, and its tests are
/// there.
#[async_trait]
impl PriceListRepository for InMemoryDevelopmentRepository {
    async fn find_action(
        &self,
        ids: (Uuid, Uuid),
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let row = state.of(ids.0, false).find(|row| row.id() == ids.1);
        let mut lists = row.into_iter().flat_map(|row| &row.lists);
        match lists.find(|row| row.action_id == action_id) {
            Some(row) if row.list.saved_by_member_id != member_id => {
                Err(UseCaseError::NotFound("price list"))
            }
            found => Ok(found.map(|row| row.list.id)),
        }
    }

    async fn save(
        &self,
        write: PriceListWrite,
        action_id: Uuid,
        content: &PriceListContent,
    ) -> Result<Uuid, UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let row = state.row(write.development_id).unwrap();
        row.check(&write)?;
        row.check_content(write.price_list_id, content)?;
        row.lists.push(ListRow {
            action_id,
            list: PriceList {
                id: write.price_list_id,
                starts_on: content.days.starts_on,
                ends_on: content.days.ends_on,
                saved_by_member_id: write.member_id,
                saved_at: clock::now(),
                started_before_a_correction: false,
            },
            prices: content.prices.clone(),
            changes: Vec::new(),
        });
        row.change_catalog();
        row.record(DevelopmentEventKind::PriceListAdded, write.member_id)
            .price_list_starts_on = Some(content.days.starts_on);
        state.events.push(write.audit);
        Ok(write.price_list_id)
    }

    async fn find(
        &self,
        ids: (Uuid, Uuid),
        price_list_id: Uuid,
        today: Date,
    ) -> Result<Option<StoredPriceList>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let row = state.of(ids.0, false).find(|row| row.id() == ids.1);
        Ok(row.and_then(|row| {
            let saved = row.lists.iter().find(|one| one.list.id == price_list_id)?;
            let prices = saved.prices.iter().filter_map(|(id, price)| {
                let plan = row.plan(*id).filter(|plan| !plan.is_removed)?;
                Some(ListedPrice {
                    floor_plan_id: *id,
                    floor_plan_name: plan.floor_plan.data().name.clone(),
                    is_floor_plan_removed: false,
                    price: *price,
                })
            });
            Some(StoredPriceList {
                state: saved.list.state(row.current_id(today), today),
                price_list: saved.list.clone(),
                catalog_version: row.development.record().catalog_version,
                prices: prices.collect(),
            })
        }))
    }

    async fn list(
        &self,
        ids: (Uuid, Uuid),
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<(PriceList, PriceListState)>, u64), UseCaseError> {
        let state = self.state.lock().unwrap();
        let row = state.of(ids.0, false).find(|row| row.id() == ids.1);
        let lists = row.into_iter().flat_map(|row| {
            let current_id = row.current_id(today);
            let lists = row.lists.iter().map(|row| row.list.clone());
            lists.map(move |list| (list.clone(), list.state(current_id, today)))
        });
        let mut lists: Vec<_> = lists.collect();
        lists.sort_by_key(|(list, _)| std::cmp::Reverse(list.starts_on));
        Ok(paged(lists, page))
    }

    async fn correct(
        &self,
        write: PriceListWrite,
        content: &PriceListContent,
        corrections: &Corrections,
    ) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let row = state.row(write.development_id).unwrap();
        row.check(&write)?;
        row.check_content(write.price_list_id, content)?;
        let change = PriceListChange {
            floor_plan_name: None,
            from: None,
            to: None,
            days: None,
            changed_by_member_id: write.member_id,
            changed_at: clock::now(),
        };
        let days = corrections.days.map(|days| PriceListChange {
            days: Some(days),
            ..change.clone()
        });
        let prices = corrections.prices.iter().map(|one| PriceListChange {
            floor_plan_name: row
                .plan(one.floor_plan_id)
                .map(|plan| plan.floor_plan.data().name.clone()),
            from: one.from,
            to: one.to,
            ..change.clone()
        });
        let changes: Vec<_> = days.into_iter().chain(prices).collect();
        let mut lists = row.lists.iter_mut();
        let saved = lists
            .find(|one| one.list.id == write.price_list_id)
            .unwrap();
        let today = clock::business_date(clock::now());
        if corrections.days.is_some() && saved.list.starts_on <= today {
            saved.list.started_before_a_correction = true;
        }
        saved.list.starts_on = content.days.starts_on;
        saved.list.ends_on = content.days.ends_on;
        saved.prices = content.prices.clone();
        saved.changes.splice(0..0, changes);
        row.change_catalog();
        row.record(DevelopmentEventKind::PriceListCorrected, write.member_id)
            .price_list_starts_on = Some(content.days.starts_on);
        state.events.push(write.audit);
        Ok(())
    }

    async fn remove(&self, write: PriceListWrite) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let row = state.row(write.development_id).unwrap();
        row.check(&write)?;
        let today = clock::business_date(clock::now());
        let count = row.lists.len();
        row.lists.retain(|one| {
            one.list.id != write.price_list_id
                || one.list.starts_on <= today
                || one.list.started_before_a_correction
        });
        if row.lists.len() == count {
            return Err(UseCaseError::Refused("Já começou.".into()));
        }
        row.change_catalog();
        row.record(DevelopmentEventKind::PriceListRemoved, write.member_id);
        state.events.push(write.audit);
        Ok(())
    }

    async fn list_changes(
        &self,
        ids: (Uuid, Uuid),
        price_list_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<PriceListChange>, u64), UseCaseError> {
        let state = self.state.lock().unwrap();
        let row = state.of(ids.0, false).find(|row| row.id() == ids.1);
        let mut lists = row.into_iter().flat_map(|row| &row.lists);
        let saved = lists.find(|row| row.list.id == price_list_id);
        let changes = saved.map(|row| row.changes.clone()).unwrap_or_default();
        Ok(paged(changes, page))
    }

    async fn list_notices(
        &self,
        workspace_id: Uuid,
        today: Date,
        until: Date,
        page: PageRequest,
    ) -> Result<(Vec<PriceListNotice>, u64), UseCaseError> {
        let state = self.state.lock().unwrap();
        let notices = state.of(workspace_id, false).filter_map(|row| {
            let lists = row.lists.iter().map(|row| &row.list);
            let last = lists.max_by_key(|list| list.starts_on)?;
            let ends_on = last.ends_on?;
            let is_offered = row.plans.iter().any(|plan| {
                let availability = plan.floor_plan.data().availability;
                !plan.is_removed && availability != Availability::Unavailable
            });
            (last.starts_on <= today && ends_on <= until && is_offered).then(|| PriceListNotice {
                development_id: row.id(),
                development_name: row.development.data().name.clone(),
                ends_on,
            })
        });
        let mut notices: Vec<_> = notices.collect();
        notices.sort_by_key(|notice| notice.ends_on);
        Ok(paged(notices, page))
    }
}
