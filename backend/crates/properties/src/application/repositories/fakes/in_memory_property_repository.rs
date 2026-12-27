use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError, clock};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{
    AddressMatch, ArrivalToReview, CapturedProperty, HistoryEvent, HistoryLine, PricedLine,
    PropertyAddress, PropertyChange, PropertyFilter, PropertyGroup, PropertyRepository,
    RemovedProperty, StatePlaces, StoredProperty,
};
use crate::application::scope::{Reach, SeenBy};
use crate::enterprise::entities::{Listing, Property, PropertyRecord};
use crate::enterprise::value_objects::{
    BelongsTo, HistoryKind, PriceKind, RegistryNumber, Section,
};

pub(super) struct Row {
    action_id: Uuid,
    pub(super) stored: StoredProperty,
    pub(super) owners: Vec<Uuid>,
    pub(super) registry_number: Option<RegistryNumber>,
    removed: Option<(OffsetDateTime, Uuid)>,
    history: Vec<HistoryLine>,
}

#[derive(Default)]
pub struct InMemoryPropertyRepository {
    rows: Mutex<Vec<Row>>,
    events: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryPropertyRepository {
    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }

    pub(super) fn publish(&self, event: OutboxEvent) {
        self.events.lock().unwrap().push(event);
    }

    pub(super) fn change(
        &self,
        before: &Property,
        after: Property,
        event: HistoryEvent,
        member_id: Uuid,
        apply: impl FnOnce(&mut Row),
    ) -> Result<(), UseCaseError> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .iter_mut()
            .find(|row| row.stored.property == *before && row.removed.is_none())
            .ok_or_else(|| UseCaseError::Conflict("property".into()))?;
        row.stored.property = after;
        row.history.extend(lines(vec![event], member_id));
        apply(row);
        Ok(())
    }

    pub(super) fn read<T>(
        &self,
        workspace_id: Uuid,
        is_removed: bool,
        map: impl Fn(&Row) -> Option<T>,
    ) -> Vec<T> {
        let rows = self.rows.lock().unwrap();
        rows.iter()
            .rev()
            .filter(|row| row.stored.property.record().workspace_id == workspace_id)
            .filter(|row| row.removed.is_some() == is_removed)
            .filter_map(map)
            .collect()
    }

    pub(super) fn read_seen<T>(
        &self,
        seen: SeenBy,
        is_removed: bool,
        map: impl Fn(&Row) -> Option<T>,
    ) -> Vec<T> {
        self.read(seen.workspace_id, is_removed, |row| {
            includes(seen, row.stored.property.record())
                .then(|| map(row))
                .flatten()
        })
    }

    pub fn history(&self, workspace_id: Uuid, id: Uuid) -> Vec<HistoryLine> {
        let of_property = |row: &Row| {
            let is_it = row.stored.property.record().id == id;
            is_it.then(|| row.history.iter().rev().cloned().collect::<Vec<_>>())
        };
        let found = self.read(workspace_id, false, of_property);
        found.into_iter().flatten().collect()
    }
}

fn includes(seen: SeenBy, record: &PropertyRecord) -> bool {
    let is_captors = |listing: &Listing| {
        seen.member_id.is_some() && listing.captor_member_id == seen.member_id && !record.is_leaving
    };
    match (&record.listing, seen.reach) {
        (None, Reach::Account) => true,
        (None, Reach::Registered) => Some(record.registered_by_member_id) == seen.member_id,
        (Some(_), Reach::Agency) => true,
        (Some(listing), Reach::Team) => {
            (listing.belongs_to == BelongsTo::Agency && record.anonymized_at.is_none())
                || is_captors(listing)
        }
        (Some(listing), Reach::Captor) => is_captors(listing),
        _ => false,
    }
}

fn lines(events: Vec<HistoryEvent>, changed_by_member_id: Uuid) -> Vec<HistoryLine> {
    let changed_at = clock::now();
    let line = |event| HistoryLine {
        event,
        changed_by_member_id: Some(changed_by_member_id),
        changed_at,
        reason: None,
    };
    events.into_iter().map(line).collect()
}

fn other_street(zip_code: &Option<String>, one: &Option<String>, other: &Option<String>) -> bool {
    let is_of_a_town = zip_code.as_ref().is_some_and(|code| code.ends_with("000"));
    is_of_a_town && differs(one, other)
}

fn same_address(one: &Property, other: &Property) -> bool {
    let (one, other) = (one.data(), other.data());
    one.zip_code.is_some()
        && one.number.is_some()
        && one.zip_code == other.zip_code
        && one.number == other.number
        && one.complement == other.complement
        && !other_street(&one.zip_code, &one.street, &other.street)
        && !differs(&one.block, &other.block)
        && !differs(&one.unit, &other.unit)
}

fn found(property: &Property) -> AddressMatch {
    AddressMatch {
        id: property.record().id,
        code: property.code(),
        title: property.data().title(),
        district: property.data().district.clone(),
    }
}

fn differs(ours: &Option<String>, theirs: &Option<String>) -> bool {
    ours.is_some() && theirs.is_some() && ours != theirs
}

pub(super) fn paged<T>(all: Vec<T>, page: PageRequest) -> (Vec<T>, u64) {
    let total = all.len() as u64;
    let skipped = usize::try_from(page.offset()).unwrap();
    let rows = all.into_iter().skip(skipped);
    (rows.take(page.per_page as usize).collect(), total)
}

fn keeps(property: &Property, filter: &PropertyFilter) -> bool {
    let data = property.data();
    filter.statuses.contains(&property.record().status)
        && !(filter.without_anonymized && property.record().anonymized_at.is_some())
        && match filter.purpose {
            Some(PriceKind::Sale) => data.purpose.has_sale(),
            Some(PriceKind::Rent) => data.purpose.has_rent(),
            None => true,
        }
        && filter
            .category
            .is_none_or(|category| category == data.category)
        && is_of(property.record().listing.as_ref(), filter)
}

fn is_of(listing: Option<&Listing>, filter: &PropertyFilter) -> bool {
    let captor = listing.and_then(|listing| listing.captor_member_id);
    filter
        .belongs_to
        .is_none_or(|side| listing.is_some_and(|listing| listing.belongs_to == side))
        && filter
            .captor_member_ids
            .iter()
            .all(|id| captor == Some(*id))
}

#[async_trait]
impl PropertyRepository for InMemoryPropertyRepository {
    async fn register(
        &self,
        actor: &Actor,
        property: &Property,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let now = clock::now();
        let record = property.record();
        let mut rows = self.rows.lock().unwrap();
        let of_workspace =
            |row: &&Row| row.stored.property.record().workspace_id == record.workspace_id;
        let code_number = i32::try_from(rows.iter().filter(of_workspace).count()).unwrap() + 1;
        let repeated = rows
            .iter()
            .filter(of_workspace)
            .find(|row| row.action_id == action_id);
        if let Some(row) = repeated {
            let first = row.stored.property.record();
            let is_theirs = |id: Uuid| id == first.registered_by_member_id;
            return match actor.agency_member_id().is_none_or(is_theirs) {
                true => Ok(first.id),
                false => Err(UseCaseError::NotFound("property")),
            };
        }
        let prices = property.data().informed_prices().into_iter();
        let mut events = vec![HistoryEvent::Registered];
        events.extend(prices.map(HistoryEvent::PriceChanged));
        rows.push(Row {
            action_id,
            stored: StoredProperty {
                property: Property::restore(PropertyRecord {
                    code_number,
                    ..record.clone()
                }),
                has_price_history: false,
                is_checked_for_site: None,
                created_at: now,
                updated_at: now,
            },
            owners: Vec::new(),
            registry_number: None,
            removed: None,
            history: lines(events, record.registered_by_member_id),
        });
        self.events.lock().unwrap().push(audit);
        Ok(record.id)
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<StoredProperty>, UseCaseError> {
        let stored =
            |row: &Row| (row.stored.property.record().id == id).then(|| row.stored.clone());
        Ok(self.read(workspace_id, false, stored).pop())
    }

    async fn find_removed(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Property>, UseCaseError> {
        let property = |row: &Row| {
            let property = &row.stored.property;
            (property.record().id == id).then(|| property.clone())
        };
        Ok(self.read(workspace_id, true, property).pop())
    }

    /// No rental is registered here: the tests of the route have them.
    async fn new_arrivals(&self, _: Uuid, _: &[Uuid]) -> Result<HashSet<Uuid>, UseCaseError> {
        Ok(HashSet::new())
    }

    async fn find_arrival(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<Option<ArrivalToReview>, UseCaseError> {
        Ok(None)
    }

    async fn review_arrival(&self, _: &Actor, _: Uuid, _: OutboxEvent) -> Result<(), UseCaseError> {
        Err(UseCaseError::NotFound("property"))
    }

    async fn has_rental_in_force(&self, _: Uuid, _: Uuid) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn has_pending_money(&self, _: Uuid, _: Uuid) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn save(&self, _: &Actor, change: PropertyChange) -> Result<(), UseCaseError> {
        let now = clock::now();
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .iter_mut()
            .find(|row| row.stored.property == change.before)
            .filter(|row| row.removed.is_some() == (change.kind == HistoryKind::Restored))
            .ok_or_else(|| UseCaseError::Conflict("property".into()))?;
        let (before, after) = (&change.before, &change.after);
        let prices = before.data().price_changes(after.data());
        let sections = before.data().changed_sections(after.data());
        row.stored.has_price_history |= prices.iter().any(|price| price.from_cents.is_some());
        row.stored.property = after.clone();
        row.stored.updated_at = now;
        row.removed = (change.kind == HistoryKind::Removed).then_some((now, change.member_id));
        let mut events = Vec::new();
        match change.kind {
            HistoryKind::Updated if sections.is_empty() => {}
            HistoryKind::Updated => events.push(HistoryEvent::Updated(sections)),
            HistoryKind::Registered => events.push(HistoryEvent::Registered),
            HistoryKind::Removed => events.push(HistoryEvent::Removed),
            HistoryKind::Restored => events.push(HistoryEvent::Restored),
            HistoryKind::Arrived => events.push(HistoryEvent::Arrived),
            HistoryKind::StatusChanged => events.push(HistoryEvent::StatusChanged {
                from: Some(before.record().status),
                to: Some(after.record().status),
            }),
        }
        events.extend(prices.into_iter().map(HistoryEvent::PriceChanged));
        row.history.extend(lines(events, change.member_id));
        self.events.lock().unwrap().push(change.audit);
        Ok(())
    }

    async fn change_captor(
        &self,
        _: &Actor,
        _: Uuid,
        change: PropertyChange,
    ) -> Result<(), UseCaseError> {
        let event = HistoryEvent::Updated(vec![Section::Captor]);
        let PropertyChange { before, after, .. } = change;
        self.change(&before, after, event, change.member_id, |_| {})?;
        self.publish(change.audit);
        Ok(())
    }

    async fn list(
        &self,
        seen: SeenBy,
        filter: &PropertyFilter,
        page: PageRequest,
    ) -> Result<(Vec<StoredProperty>, u64), UseCaseError> {
        let everyone = |row: &Row| Some(row.stored.property.record().id);
        let ids = self.read_seen(seen, false, everyone);
        let repeated = self.list_repeated(seen, &ids).await?;
        let is_repeated = |id: Uuid| repeated.iter().any(|(of, _)| *of == id);
        let kept = |row: &Row| {
            let property = &row.stored.property;
            let is_kept = keeps(property, filter)
                && (!filter.may_be_repeated || is_repeated(property.record().id))
                && !(filter.without_captor
                    && property
                        .record()
                        .listing
                        .as_ref()
                        .is_some_and(|listing| listing.captor_member_id.is_some()));
            is_kept.then(|| row.stored.clone())
        };
        Ok(paged(self.read_seen(seen, false, kept), page))
    }

    async fn count_by(
        &self,
        seen: SeenBy,
        filter: &PropertyFilter,
        group: PropertyGroup,
    ) -> Result<HashMap<String, u64>, UseCaseError> {
        let key = |row: &Row| {
            let property = &row.stored.property;
            keeps(property, filter).then(|| match group {
                PropertyGroup::Status => property.record().status.as_str(),
                PropertyGroup::Purpose => property.data().purpose.as_str(),
                PropertyGroup::Category => property.data().category.as_str(),
            })
        };
        let mut counts: HashMap<String, u64> = HashMap::new();
        for key in self.read_seen(seen, false, key) {
            *counts.entry(key.to_string()).or_default() += 1;
        }
        Ok(counts)
    }

    async fn list_removed(
        &self,
        seen: SeenBy,
        page: PageRequest,
    ) -> Result<(Vec<RemovedProperty>, u64), UseCaseError> {
        let removed = |row: &Row| {
            let property = &row.stored.property;
            let (removed_at, removed_by_member_id) = row.removed?;
            Some(RemovedProperty {
                id: property.record().id,
                code: property.code(),
                title: property.data().title(),
                city: property.data().city.clone(),
                district: property.data().district.clone(),
                removed_at,
                removed_by_member_id,
            })
        };
        Ok(paged(self.read_seen(seen, true, removed), page))
    }

    async fn list_repeated(
        &self,
        seen: SeenBy,
        ids: &[Uuid],
    ) -> Result<Vec<(Uuid, AddressMatch)>, UseCaseError> {
        let one = |row: &Row| Some((row.stored.property.clone(), row.registry_number.clone()));
        let all = self.read_seen(seen, false, one);
        let mut repeated = Vec::new();
        for (property, number) in &all {
            let id = property.record().id;
            for (other, other_number) in &all {
                let is_same =
                    same_address(property, other) || (number.is_some() && number == other_number);
                if ids.contains(&id) && other.record().id != id && is_same {
                    repeated.push((id, found(other)));
                }
            }
        }
        Ok(repeated)
    }

    async fn list_captured(&self, seen: SeenBy) -> Result<Vec<CapturedProperty>, UseCaseError> {
        Ok(self.read_seen(seen, false, |row| {
            let AddressMatch {
                id, code, title, ..
            } = found(&row.stored.property);
            Some(CapturedProperty { id, code, title })
        }))
    }

    async fn list_captors(&self, seen: SeenBy) -> Result<Vec<Uuid>, UseCaseError> {
        let captor = |row: &Row| {
            let listing = row.stored.property.record().listing.as_ref()?;
            listing.captor_member_id
        };
        let mut captors = self.read_seen(seen, false, captor);
        captors.sort_unstable();
        captors.dedup();
        Ok(captors)
    }

    async fn list_places(&self, seen: SeenBy) -> Result<Vec<StatePlaces>, UseCaseError> {
        let place = |row: &Row| {
            let data = row.stored.property.data();
            Some(StatePlaces {
                state: data.state.clone(),
                city: data.city.clone(),
                districts: vec![data.district.clone()],
            })
        };
        Ok(self.read_seen(seen, false, place))
    }

    async fn list_matches(
        &self,
        seen: SeenBy,
        address: &PropertyAddress,
        except_id: Option<Uuid>,
    ) -> Result<Vec<AddressMatch>, UseCaseError> {
        let same = |row: &Row| {
            let property = &row.stored.property;
            let data = property.data();
            let is_same = data.zip_code.as_ref() == Some(&address.zip_code)
                && data.number.as_ref() == Some(&address.number)
                && data.complement == address.complement
                && !other_street(&data.zip_code, &data.street, &address.street)
                && !differs(&data.block, &address.block)
                && !differs(&data.unit, &address.unit)
                && Some(property.record().id) != except_id;
            is_same.then(|| found(property))
        };
        Ok(self.read_seen(seen, false, same))
    }

    async fn list_price_changes(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<PricedLine>, u64), UseCaseError> {
        let prices = self.history(workspace_id, id).into_iter();
        let prices = prices.filter_map(|line| match line.event {
            HistoryEvent::PriceChanged(price) => Some(PricedLine {
                price,
                changed_by_member_id: line.changed_by_member_id,
                changed_at: line.changed_at,
            }),
            _ => None,
        });
        Ok(paged(prices.collect(), page))
    }

    async fn list_history(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<HistoryLine>, u64), UseCaseError> {
        Ok(paged(self.history(workspace_id, id), page))
    }
}
