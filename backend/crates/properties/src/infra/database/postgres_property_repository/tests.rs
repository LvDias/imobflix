use rust_decimal::Decimal;
use serde_json::json;
use shared_kernel::{Actor, AuditAction, AuditChanges};
use time::macros::date;

use super::*;
use crate::application::audit::property_event;
use crate::application::scope::{Access, Scope};
use crate::application::usecases::property::{MANAGE, READ, READ_DOCUMENTS, WRITE};
use crate::enterprise::entities::{Listing, PropertyData};
use crate::enterprise::value_objects::{BelongsTo, Guarantee, Purpose, TaxPeriod};
use crate::test_support::{actor, flat, migrated};

struct Scene {
    pool: PgPool,
    repository: PostgresPropertyRepository,
    ana: Actor,
    member_id: Uuid,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        Self {
            pool: pool.clone(),
            repository: PostgresPropertyRepository::new(pool.clone()),
            ana: actor(Uuid::now_v7(), &[]),
            member_id: Uuid::now_v7(),
        }
    }

    fn of_another_account(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            repository: PostgresPropertyRepository::new(self.pool.clone()),
            ana: actor(Uuid::now_v7(), &[]),
            member_id: Uuid::now_v7(),
        }
    }

    fn workspace_id(&self) -> Uuid {
        self.ana.workspace_id()
    }

    fn seen(&self) -> SeenBy {
        Scope::from(&self.ana).seen(Access::Everything)
    }

    fn new_property(&self, data: PropertyData) -> Property {
        let today = date!(2026 - 12 - 23);
        Property::new(self.workspace_id(), self.member_id, None, data, today).unwrap()
    }

    fn event(&self, property: &Property) -> OutboxEvent {
        let changes = AuditChanges::new();
        property_event(&self.ana, AuditAction::Updated, property, changes).unwrap()
    }

    async fn register(&self, data: PropertyData) -> Property {
        let property = self.new_property(data);
        let event = self.event(&property);
        let id = self
            .repository
            .register(&self.ana, &property, Uuid::now_v7(), event);
        self.find(id.await.unwrap()).await.unwrap().property
    }

    async fn find(&self, id: Uuid) -> Option<StoredProperty> {
        self.repository.find(self.workspace_id(), id).await.unwrap()
    }

    async fn save(
        &self,
        kind: HistoryKind,
        before: &Property,
        after: Property,
    ) -> Result<Property, UseCaseError> {
        let change = PropertyChange {
            kind,
            before: before.clone(),
            after: after.clone(),
            member_id: self.member_id,
            audit: self.event(before),
        };
        self.repository
            .save(&self.ana, change)
            .await
            .map(|()| after)
    }

    async fn update(&self, before: &Property, data: PropertyData) -> Property {
        let today = date!(2026 - 12 - 23);
        let after = before.changed(before.record().version, data, true, today);
        self.save(HistoryKind::Updated, before, after.unwrap())
            .await
            .unwrap()
    }

    async fn touch(&self, kind: HistoryKind, before: &Property) -> Property {
        let after = before.touched(before.record().version).unwrap();
        self.save(kind, before, after).await.unwrap()
    }

    async fn codes(&self, filter: PropertyFilter) -> Vec<i32> {
        let page = PageRequest::default();
        let listed = self.repository.list(self.seen(), &filter, page);
        let (found, total) = listed.await.unwrap();
        assert_eq!(found.len() as u64, total);
        let codes = found
            .iter()
            .map(|stored| stored.property.record().code_number);
        codes.collect()
    }
}

fn everything() -> PropertyFilter {
    PropertyFilter {
        text: None,
        owner_ids: vec![],
        code_number: None,
        purpose: None,
        statuses: Status::ALL.to_vec(),
        category: None,
        state: None,
        city: None,
        district: None,
        price_from: None,
        price_to: None,
        bedrooms_from: None,
        without_anonymized: false,
        authorization: None,
        belongs_to: None,
        captor_member_ids: vec![],
        may_be_repeated: false,
        without_captor: false,
        new_arrivals: false,
        sort: PropertySort::Updated,
    }
}

fn text(value: &str) -> Option<String> {
    Some(value.to_string())
}

fn decimal(value: &str) -> Option<Decimal> {
    Some(value.parse().unwrap())
}

fn full() -> PropertyData {
    PropertyData {
        purpose: Purpose::SaleAndRent,
        category: Category::Penthouse,
        manual_title: text("Vista para o parque"),
        sale_price_cents: Some(90_000_000),
        accepts_financing: Some(true),
        accepts_exchange: Some(false),
        rent_cents: Some(250_000),
        guarantees: Guarantee::ALL.to_vec(),
        available_from: Some(date!(2027 - 01 - 10)),
        condominium_fee_cents: Some(48_000),
        property_tax_cents: Some(120_000),
        property_tax_period: Some(TaxPeriod::Yearly),
        private_area: decimal("82.5"),
        total_area: decimal("120.25"),
        bedrooms: Some(3),
        suites: Some(1),
        bathrooms: Some(2),
        parking_spaces: Some(2),
        floor: Some(12),
        built_in: Some(2015),
        furnished: Some(false),
        condominium_name: text("Condomínio Inventado"),
        zip_code: text("74000000"),
        street: text("Rua Inventada"),
        number: text("10"),
        complement: text("Fundos"),
        block: text("B"),
        unit: text("1201"),
        reference_points: vec!["Parque".into(), "Escola".into()],
        description: text("Linha 1\nLinha 2"),
        private_notes: text("Chave na portaria"),
        ..flat()
    }
}

#[sqlx::test(migrations = false)]
async fn every_field_is_stored_changed_and_never_read_by_another_account(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let created = scene.register(full()).await;
    assert_eq!(*created.data(), full());
    let id = created.record().id;

    let office = PropertyData {
        purpose: Purpose::Rent,
        category: Category::Office,
        rooms: Some(4),
        floors: Some(2),
        private_bathroom: Some(true),
        sale_price_cents: None,
        accepts_financing: None,
        accepts_exchange: None,
        bedrooms: None,
        suites: None,
        ..full()
    };
    let changed = scene.update(&created, office.clone()).await;
    let stored = scene.find(id).await.unwrap();
    assert_eq!(stored.property, changed);
    assert_eq!(*stored.property.data(), office);
    assert!(stored.has_price_history);

    let bia = scene.of_another_account();
    let page = PageRequest::default();
    let (theirs, repository) = (bia.workspace_id(), &scene.repository);
    assert_eq!(bia.find(id).await, None);
    assert!(bia.codes(everything()).await.is_empty());
    assert!(repository.list_places(bia.seen()).await.unwrap().is_empty());
    let prices = repository.list_price_changes(theirs, id, page).await;
    assert_eq!(prices.unwrap(), (vec![], 0));
    let history = repository.list_history(theirs, id, page).await;
    assert_eq!(history.unwrap(), (vec![], 0));
    let address = PropertyAddress {
        zip_code: "74000000".into(),
        number: "10".into(),
        complement: text("fundos"),
        street: None,
        block: text("b"),
        unit: text("1201"),
    };
    let same = repository.list_matches(bia.seen(), &address, None).await;
    assert!(same.unwrap().is_empty());
    let foreign = Property::restore(crate::enterprise::entities::PropertyRecord {
        workspace_id: theirs,
        ..changed.record().clone()
    });
    let refused = bia.save(HistoryKind::Removed, &foreign, foreign.touched(2).unwrap());
    assert!(matches!(refused.await, Err(UseCaseError::Conflict(_))));

    scene.touch(HistoryKind::Removed, &changed).await;
    assert_eq!(repository.find_removed(theirs, id).await.unwrap(), None);
    let removed = repository.list_removed(bia.seen(), page).await;
    assert_eq!(removed.unwrap(), (vec![], 0));
}

/// The rule is written twice, for one property and for the database: they never tell apart.
#[sqlx::test(migrations = false)]
async fn the_lists_have_exactly_what_the_rule_lets_each_role_see_and_restore(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (me, colleague) = (scene.member_id, Uuid::now_v7());
    let sides = [
        (BelongsTo::Agency, Some(me)),
        (BelongsTo::Agency, Some(colleague)),
        (BelongsTo::Agency, None),
        (BelongsTo::Captor, Some(me)),
        (BelongsTo::Captor, Some(colleague)),
    ];
    let mut listings = vec![None];
    listings.extend(sides.map(|(belongs_to, captor_member_id)| {
        Some(Listing {
            belongs_to,
            captor_member_id,
        })
    }));
    let mut stored = Vec::new();
    for (listing, by, is_emptied, is_leaving) in listings
        .into_iter()
        .flat_map(|listing| [(listing.clone(), me), (listing, colleague)])
        .flat_map(|(listing, by)| [(listing.clone(), by, false), (listing, by, true)])
        .flat_map(|(listing, by, is_emptied)| {
            let is_of_captor =
                matches!(&listing, Some(listing) if listing.belongs_to == BelongsTo::Captor);
            let leaving = is_of_captor.then(|| (listing.clone(), by, is_emptied, true));
            [Some((listing, by, is_emptied, false)), leaving]
        })
        .flatten()
    {
        let data = PropertyData {
            district: format!("Bairro {:02}", stored.len()),
            ..full()
        };
        let property = Property::restore(PropertyRecord {
            listing,
            registered_by_member_id: by,
            ..scene.new_property(data).record().clone()
        });
        let event = scene.event(&property);
        let id = scene
            .repository
            .register(&scene.ana, &property, Uuid::now_v7(), event);
        let id = id.await.unwrap();
        if is_emptied {
            let emptied = "UPDATE properties.properties SET anonymized_at = now(), \
                 status = 'off_market', title_is_manual = false WHERE id = $1";
            sqlx::query(emptied).bind(id).execute(&pool).await.unwrap();
        }
        if is_leaving {
            let leaving = "UPDATE properties.properties SET leaving_since = now() WHERE id = $1";
            sqlx::query(leaving).bind(id).execute(&pool).await.unwrap();
        }
        stored.push(scene.find(id).await.unwrap().property);
    }

    let page = PageRequest::new(None, Some(100)).unwrap();
    let mut people = Vec::new();
    for permissions in [
        &[READ, WRITE, MANAGE, READ_DOCUMENTS][..],
        &[READ, MANAGE, READ_DOCUMENTS],
        &[READ, WRITE, MANAGE],
        &[READ, WRITE, READ_DOCUMENTS],
        &[READ, WRITE],
        &[READ],
        &[READ_DOCUMENTS],
        &[],
    ] {
        let person = actor(scene.workspace_id(), permissions);
        people.push((permissions, false, Scope::from(&person)));
        people.push((permissions, true, Scope::from(&person.in_agency(me))));
    }
    let allowed = |may: &dyn Fn(&PropertyRecord) -> bool| -> Vec<Uuid> {
        let records = stored.iter().map(Property::record);
        let mut ids: Vec<_> = records.filter(|it| may(it)).map(|it| it.id).collect();
        ids.sort_unstable();
        ids
    };
    for (permissions, in_agency, scope) in &people {
        for level in [Access::Overview, Access::Everything] {
            let filter = everything();
            let listed = scene.repository.list(scope.seen(level), &filter, page);
            let (rows, total) = listed.await.unwrap();
            let mut ids: Vec<_> = rows.iter().map(|row| row.property.record().id).collect();
            ids.sort_unstable();
            let expected = allowed(&|it| match scope.access(it) {
                Some(Access::Everything) => true,
                Some(Access::Overview) => level == Access::Overview,
                None => false,
            });
            let who = format!("{permissions:?} {in_agency} {level:?}");
            assert_eq!((&ids, total), (&expected, expected.len() as u64), "{who}");
            let counted = scene
                .repository
                .count_by(scope.seen(level), &filter, PropertyGroup::Status)
                .await;
            let mut by_status: HashMap<String, u64> = HashMap::new();
            for one in stored.iter().map(Property::record) {
                if expected.contains(&one.id) {
                    *by_status
                        .entry(one.status.as_str().to_string())
                        .or_default() += 1;
                }
            }
            assert_eq!(counted.unwrap(), by_status, "{who}");
            let places = scene.repository.list_places(scope.seen(level)).await;
            let places = places.unwrap().into_iter();
            let districts: Vec<_> = places.flat_map(|place| place.districts).collect();
            let shown = stored
                .iter()
                .filter(|it| expected.contains(&it.record().id));
            let shown: Vec<_> = shown.map(|it| it.data().district.clone()).collect();
            assert_eq!(districts, shown, "{who}");

            let captors = scene.repository.list_captors(scope.seen(level)).await;
            let mut captors = captors.unwrap();
            captors.sort_unstable();
            let captor_of = |it: &Property| {
                let listing = it.record().listing.as_ref()?;
                listing.captor_member_id
            };
            let seen = || {
                stored
                    .iter()
                    .filter(|it| expected.contains(&it.record().id))
            };
            let mut of_them: Vec<_> = seen().filter_map(captor_of).collect();
            of_them.sort_unstable();
            of_them.dedup();
            assert_eq!(captors, of_them, "{who}");

            for side in BelongsTo::ALL {
                for captor in [vec![], vec![colleague], vec![me, colleague]] {
                    let filter = PropertyFilter {
                        belongs_to: Some(*side),
                        captor_member_ids: captor.clone(),
                        ..everything()
                    };
                    let listed = scene.repository.list(scope.seen(level), &filter, page);
                    let is_kept = |it: &&Property| {
                        let listing = it.record().listing.as_ref();
                        listing.is_some_and(|listing| listing.belongs_to == *side)
                            && captor.iter().all(|id| captor_of(it) == Some(*id))
                    };
                    let kept = seen().filter(is_kept).count() as u64;
                    assert_eq!(listed.await.unwrap().1, kept, "{who} {side:?} {captor:?}");
                }
            }
        }
    }

    sqlx::query("UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = id")
        .execute(&pool)
        .await
        .unwrap();
    for (permissions, in_agency, scope) in &people {
        let listed = scene.repository.list_removed(scope.removable(me), page);
        let (rows, total) = listed.await.unwrap();
        let mut ids: Vec<_> = rows.iter().map(|row| row.id).collect();
        ids.sort_unstable();
        // An emptied one is not restored by anybody.
        let expected = allowed(&|it| scope.can_remove(me, it) && it.anonymized_at.is_none());
        let who = format!("{permissions:?} {in_agency}");
        assert_eq!((&ids, total), (&expected, expected.len() as u64), "{who}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_counts_are_the_totals_of_the_list_with_each_filter(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for (purpose, category, status) in [
        (Purpose::Sale, Category::Apartment, "available"),
        (Purpose::Rent, Category::Apartment, "reserved"),
        (Purpose::SaleAndRent, Category::House, "available"),
        (Purpose::SaleAndRent, Category::Lot, "off_market"),
        (Purpose::Sale, Category::House, "sold"),
    ] {
        let data = PropertyData {
            purpose,
            category,
            ..flat()
        };
        let id = scene.register(data).await.record().id;
        sqlx::query("UPDATE properties.properties SET status = $1 WHERE id = $2")
            .bind(status)
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }
    let gone = scene.register(flat()).await;
    scene.touch(HistoryKind::Removed, &gone).await;

    let page = PageRequest::default();
    let total = async |filter: PropertyFilter| {
        let listed = scene.repository.list(scene.seen(), &filter, page).await;
        listed.unwrap().1
    };
    let counts = async |statuses: &[Status], group: PropertyGroup| {
        let filter = PropertyFilter::of(statuses);
        let counted = scene.repository.count_by(scene.seen(), &filter, group);
        counted.await.unwrap()
    };
    for statuses in [Status::ALL, Status::ON_OFFER] {
        let all = total(PropertyFilter::of(statuses)).await;
        let by_status = counts(statuses, PropertyGroup::Status).await;
        let by_purpose = counts(statuses, PropertyGroup::Purpose).await;
        let by_category = counts(statuses, PropertyGroup::Category).await;
        for by in [&by_status, &by_purpose, &by_category] {
            assert_eq!(by.values().sum::<u64>(), all);
        }
        let of = |by: &HashMap<String, u64>, key: &str| by.get(key).copied().unwrap_or(0);
        for status in statuses {
            let listed = total(PropertyFilter::of(&[*status])).await;
            assert_eq!(of(&by_status, status.as_str()), listed, "{status:?}");
        }
        for category in Category::ALL {
            let filter = PropertyFilter {
                category: Some(*category),
                ..PropertyFilter::of(statuses)
            };
            let listed = total(filter).await;
            assert_eq!(of(&by_category, category.as_str()), listed, "{category:?}");
        }
        // The list finds the ones for both in each of the two.
        for kind in [PriceKind::Sale, PriceKind::Rent] {
            let filter = PropertyFilter {
                purpose: Some(kind),
                ..PropertyFilter::of(statuses)
            };
            let counted = of(&by_purpose, kind.as_str()) + of(&by_purpose, "sale_and_rent");
            assert_eq!(counted, total(filter).await, "{kind:?}");
        }
    }
    assert_eq!(total(PropertyFilter::of(Status::ALL)).await, 5);
    assert_eq!(total(PropertyFilter::of(Status::ON_OFFER)).await, 3);

    let theirs = scene.of_another_account().seen();
    let filter = PropertyFilter::of(Status::ALL);
    let counted = scene
        .repository
        .count_by(theirs, &filter, PropertyGroup::Status);
    assert!(counted.await.unwrap().is_empty());
}

#[sqlx::test(migrations = false)]
async fn whose_it_is_and_the_captor_are_kept_through_a_change(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    assert_eq!(scene.register(flat()).await.record().listing, None);
    for belongs_to in BelongsTo::ALL {
        let listing = Some(Listing {
            belongs_to: *belongs_to,
            captor_member_id: Some(Uuid::now_v7()),
        });
        let property = Property::restore(PropertyRecord {
            listing: listing.clone(),
            ..scene.new_property(flat()).record().clone()
        });
        let event = scene.event(&property);
        let id = scene
            .repository
            .register(&scene.ana, &property, Uuid::now_v7(), event);
        let found = scene.find(id.await.unwrap()).await.unwrap().property;
        assert_eq!(found.record().listing, listing);
        scene.touch(HistoryKind::Removed, &found).await;
        let removed = scene
            .repository
            .find_removed(scene.workspace_id(), found.record().id);
        assert_eq!(removed.await.unwrap().unwrap().record().listing, listing);
    }
    for (belongs_to, leaves, has_left) in [
        ("agency", true, false),
        ("agency", true, true),
        ("captor", false, true),
    ] {
        let refused = sqlx::query(
            "UPDATE properties.properties SET belongs_to = $1, captor_member_id = id, \
             leaving_since = CASE WHEN $2 THEN now() END, transferred_at = CASE WHEN $3 THEN now() END",
        );
        let refused = refused.bind(belongs_to).bind(leaves).bind(has_left);
        assert!(refused.execute(&pool).await.is_err(), "{belongs_to}");
    }
    for (belongs_to, captor) in [
        (None, Some(scene.member_id)),
        (Some("captor"), None),
        (Some("nobody"), None),
    ] {
        let refused =
            sqlx::query("UPDATE properties.properties SET belongs_to = $1, captor_member_id = $2")
                .bind(belongs_to)
                .bind(captor);
        assert!(refused.execute(&pool).await.is_err(), "{belongs_to:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn codes_follow_in_each_account_and_are_never_used_again(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (first, second) = tokio::join!(scene.register(flat()), scene.register(flat()));
    let mut codes = [first.record().code_number, second.record().code_number];
    codes.sort_unstable();
    assert_eq!(codes, [1, 2]);
    scene.touch(HistoryKind::Removed, &second).await;
    assert_eq!(scene.register(flat()).await.code(), "IM-0003");
    let bia = scene.of_another_account();
    assert_eq!(bia.register(flat()).await.code(), "IM-0001");
}

#[sqlx::test(migrations = false)]
async fn a_repeated_action_at_the_same_time_saves_once(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let action_id = Uuid::now_v7();
    let register = async || {
        let property = scene.new_property(flat());
        let event = scene.event(&property);
        let saved = scene
            .repository
            .register(&scene.ana, &property, action_id, event);
        saved.await.unwrap()
    };
    let (first, second) = tokio::join!(register(), register());
    assert_eq!(first, second);
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM kernel.outbox), (SELECT count(*) FROM properties.history)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (1, 1));
    assert_eq!(scene.register(flat()).await.code(), "IM-0002");
}

#[sqlx::test(migrations = false)]
async fn an_old_version_or_a_repeated_removal_saves_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let created = scene.register(flat()).await;
    let changed = scene.update(&created, full()).await;
    for (kind, before) in [
        (HistoryKind::Updated, &created),
        (HistoryKind::Removed, &created),
        (HistoryKind::Restored, &changed),
    ] {
        let after = before.touched(before.record().version).unwrap();
        let refused = scene.save(kind, before, after).await;
        assert!(
            matches!(refused, Err(UseCaseError::Conflict(_))),
            "{kind:?}"
        );
    }
    let id = created.record().id;
    let removed = scene.touch(HistoryKind::Removed, &changed).await;
    let again = scene.save(HistoryKind::Removed, &removed, removed.touched(3).unwrap());
    assert!(matches!(again.await, Err(UseCaseError::Conflict(_))));
    assert_eq!(scene.find(id).await, None);

    let (workspace_id, page) = (scene.workspace_id(), PageRequest::default());
    let who = Scope::from(&actor(workspace_id, &[WRITE]));
    for (seen, expected) in [
        (scene.seen(), 1),
        (who.removable(scene.member_id), 1),
        (who.removable(Uuid::now_v7()), 0),
    ] {
        let listed = scene.repository.list_removed(seen, page);
        let (rows, total) = listed.await.unwrap();
        assert_eq!((rows.len(), total), (expected, expected as u64));
        assert!(
            rows.iter()
                .all(|row| row.removed_by_member_id == scene.member_id)
        );
    }
    scene.touch(HistoryKind::Restored, &removed).await;
    assert_eq!(scene.find(id).await.unwrap().property.data(), &full());
    let lines = scene.repository.list_history(workspace_id, id, page);
    let (lines, total) = lines.await.unwrap();
    assert_eq!((lines.len(), total), (6, 6));
    assert_eq!(lines[0].event, HistoryEvent::Restored);
    assert_eq!(lines[1].event, HistoryEvent::Removed);
    assert_eq!(lines[5].event, HistoryEvent::Registered);
}

#[sqlx::test(migrations = false)]
async fn a_dropped_price_and_a_status_are_kept_in_the_history(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let created = scene.register(full()).await;
    let id = created.record().id;
    let rent = PropertyData {
        purpose: Purpose::Rent,
        ..full()
    };
    let changed = scene.update(&created, rent).await;
    let rented = changed.with_status(2, Status::Rented).unwrap();
    scene
        .save(HistoryKind::StatusChanged, &changed, rented)
        .await
        .unwrap();

    let workspace_id = scene.workspace_id();
    let page = PageRequest::default();
    let prices = scene.repository.list_price_changes(workspace_id, id, page);
    let (prices, total) = prices.await.unwrap();
    let dropped = PriceChange {
        kind: PriceKind::Sale,
        from_cents: Some(90_000_000),
        to_cents: None,
    };
    assert_eq!((prices[0].price, total), (dropped, 3));
    assert!(
        prices[1..]
            .iter()
            .all(|line| line.price.from_cents.is_none())
    );
    assert_eq!(prices[0].changed_by_member_id, Some(scene.member_id));
    let first = PageRequest::new(None, Some(1)).unwrap();
    let newest = scene.repository.list_history(workspace_id, id, first);
    let (newest, total) = newest.await.unwrap();
    assert_eq!((newest.len(), total), (1, 6));
    let status = HistoryEvent::StatusChanged {
        from: Some(Status::Available),
        to: Some(Status::Rented),
    };
    assert_eq!(newest[0].event, status);
}

async fn by_two<T, F>(list: impl Fn(PageRequest) -> F) -> Vec<T>
where
    F: Future<Output = Result<(Vec<T>, u64), UseCaseError>>,
{
    let mut all = Vec::new();
    for number in 1.. {
        let page = PageRequest::new(Some(number), Some(2)).unwrap();
        let (rows, total) = list(page).await.unwrap();
        if rows.is_empty() {
            assert_eq!(all.len() as u64, total);
            break;
        }
        all.extend(rows);
    }
    all
}

#[sqlx::test(migrations = false)]
async fn pages_neither_repeat_nor_skip_lines_of_the_same_instant(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (repository, workspace_id) = (&scene.repository, scene.workspace_id());
    let created = scene.register(full()).await;
    let id = created.record().id;
    let repriced = PropertyData {
        sale_price_cents: Some(80_000_000),
        rent_cents: Some(240_000),
        ..full()
    };
    scene.update(&created, repriced).await;
    let price = |line: &PriceChange| (line.kind, line.from_cents, line.to_cents);
    let (sale, rent) = (PriceKind::Sale, PriceKind::Rent);
    let expected = [
        (rent, Some(250_000), Some(240_000)),
        (sale, Some(90_000_000), Some(80_000_000)),
        (rent, None, Some(250_000)),
        (sale, None, Some(90_000_000)),
    ];
    let prices = by_two(|page| repository.list_price_changes(workspace_id, id, page)).await;
    let prices: Vec<_> = prices.iter().map(|line| price(&line.price)).collect();
    assert_eq!(prices, expected);

    let history = by_two(|page| repository.list_history(workspace_id, id, page)).await;
    let kinds: Vec<_> = history
        .iter()
        .map(|line| match &line.event {
            HistoryEvent::PriceChanged(line) => Some(price(line)),
            _ => None,
        })
        .collect();
    let [last_rent, last_sale, first_rent, first_sale] = expected.map(Some);
    assert_eq!(
        kinds,
        [last_rent, last_sale, first_rent, first_sale, None],
        "a change of price alone has its own lines and no updated one"
    );

    for _ in 0..4 {
        let property = scene.register(flat()).await;
        scene.touch(HistoryKind::Removed, &property).await;
    }
    sqlx::query("UPDATE properties.properties SET deleted_at = now() WHERE deleted_at IS NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    let removed = by_two(|page| repository.list_removed(scene.seen(), page)).await;
    let codes: Vec<_> = removed.iter().map(|row| row.code.as_str()).collect();
    assert_eq!(codes, ["IM-0005", "IM-0004", "IM-0003", "IM-0002"]);
}

#[sqlx::test(migrations = false)]
async fn the_list_filters_and_sorts_with_empty_values_last(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for data in [
        PropertyData {
            sale_price_cents: Some(300),
            private_area: decimal("80"),
            bedrooms: Some(3),
            condominium_name: text("Edifício Araçá"),
            ..flat()
        },
        PropertyData {
            purpose: Purpose::SaleAndRent,
            sale_price_cents: Some(100),
            rent_cents: Some(900),
            district: "setor  bueno".into(),
            ..flat()
        },
        PropertyData {
            purpose: Purpose::Rent,
            rent_cents: Some(500),
            private_area: decimal("200"),
            ..flat()
        },
        PropertyData {
            category: Category::Farm,
            total_area: decimal("12.5"),
            city: "Anápolis".into(),
            district: "Zona Rural".into(),
            ..flat()
        },
    ] {
        scene.register(data).await;
    }
    let sorted = |sort, purpose| PropertyFilter {
        sort,
        purpose,
        ..everything()
    };
    let (sale, rent) = (Some(PriceKind::Sale), Some(PriceKind::Rent));
    let by_text = |value: &str, code_number| PropertyFilter {
        text: text(value),
        code_number,
        ..everything()
    };
    let in_city = |city, district| PropertyFilter {
        state: text("GO"),
        city: text(city),
        district,
        ..everything()
    };
    for (filter, expected) in [
        (everything(), vec![4, 3, 2, 1]),
        (sorted(PropertySort::PriceAsc, sale), vec![2, 1, 4]),
        (sorted(PropertySort::PriceDesc, sale), vec![1, 2, 4]),
        (sorted(PropertySort::PriceAsc, rent), vec![3, 2]),
        (sorted(PropertySort::AreaAsc, None), vec![1, 3, 4, 2]),
        (sorted(PropertySort::AreaDesc, None), vec![4, 3, 1, 2]),
        (by_text("ARACA", None), vec![1]),
        (by_text("im-000", None), vec![4, 3, 2, 1]),
        (by_text("im", None), vec![]),
        (by_text("-", None), vec![]),
        (by_text("im-3", Some(3)), vec![3]),
        (by_text("50%", None), vec![]),
        (in_city("goiania", text("Setor Bueno")), vec![3, 2, 1]),
        (in_city("Anápolis", None), vec![4]),
        (
            PropertyFilter {
                price_from: Some(100),
                price_to: Some(299),
                ..sorted(PropertySort::Updated, sale)
            },
            vec![2],
        ),
        (
            PropertyFilter {
                price_from: Some(600),
                ..sorted(PropertySort::Updated, rent)
            },
            vec![2],
        ),
        (
            PropertyFilter {
                bedrooms_from: Some(3),
                ..everything()
            },
            vec![1],
        ),
        (
            PropertyFilter {
                category: Some(Category::Farm),
                ..everything()
            },
            vec![4],
        ),
        (
            PropertyFilter {
                statuses: vec![Status::Sold],
                ..everything()
            },
            vec![],
        ),
    ] {
        assert_eq!(scene.codes(filter.clone()).await, expected, "{filter:?}");
    }
    let places = scene.repository.list_places(scene.seen());
    let places = places.await.unwrap();
    let shown: Vec<_> = places
        .iter()
        .map(|place| (place.city.as_str(), place.districts.len()))
        .collect();
    assert_eq!(shown, [("Anápolis", 1), ("Goiânia", 1)]);
    let second = PageRequest::new(Some(2), Some(3)).unwrap();
    let filter = everything();
    let listed = scene.repository.list(scene.seen(), &filter, second);
    let (rows, total) = listed.await.unwrap();
    assert_eq!((rows.len(), total), (1, 4));
}

#[sqlx::test(migrations = false)]
async fn the_same_address_ignores_case_accents_and_removed_ones(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let created = scene.register(full()).await;
    let address = |unit: Option<&str>| PropertyAddress {
        zip_code: "74000000".into(),
        number: "10".into(),
        complement: text(" FUNDOS"),
        street: None,
        block: text("b"),
        unit: unit.map(String::from),
    };
    let id = created.record().id;
    let matches = async |unit, except_id| {
        let address = address(unit);
        let found = scene
            .repository
            .list_matches(scene.seen(), &address, except_id);
        found.await.unwrap().len()
    };
    assert_eq!(matches(Some("1201"), None).await, 1);
    assert_eq!(matches(Some("1202"), None).await, 0);
    assert_eq!(matches(None, None).await, 1);
    assert_eq!(matches(Some("1201"), Some(id)).await, 0);
    scene.touch(HistoryKind::Removed, &created).await;
    assert_eq!(matches(Some("1201"), None).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_outbox_has_no_address_nor_text_of_the_property(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let created = scene.register(flat()).await;
    let changes = crate::application::audit::data_changes(created.data(), &full());
    let event = property_event(&scene.ana, AuditAction::Updated, &created, changes).unwrap();
    let after = created.changed(1, full(), true, date!(2026 - 12 - 23));
    let change = PropertyChange {
        kind: HistoryKind::Updated,
        before: created,
        after: after.unwrap(),
        member_id: scene.member_id,
        audit: event,
    };
    scene.repository.save(&scene.ana, change).await.unwrap();
    let recorded: serde_json::Value =
        sqlx::query_scalar("SELECT payload->'changes' FROM kernel.outbox ORDER BY id DESC LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    let changed = json!({ "changed": true });
    assert_eq!(
        recorded,
        json!({
            "sale_price_cents": [null, 90_000_000], "rent_price_cents": [null, 250_000],
            "purpose_and_title": changed, "prices": changed, "features": changed,
            "location": changed, "description": changed, "private_notes": changed,
        })
    );
}

#[sqlx::test(migrations = false)]
async fn another_one_with_the_same_whole_address_or_registry_number_may_be_the_same(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let at = |number: &str, complement: &str, block: &str, unit: &str| PropertyData {
        zip_code: text("74000000"),
        number: text(number),
        complement: text(complement).filter(|value| !value.is_empty()),
        block: text(block).filter(|value| !value.is_empty()),
        unit: text(unit).filter(|value| !value.is_empty()),
        ..flat()
    };
    let mut ids = Vec::new();
    for data in [
        at("10", "Fundos", "B", "1201"),
        at("10", " fúndos ", "", "1201"),
        at("10", "Fundos", "B", "1202"),
        at("10", "", "B", "1201"),
        at("11", "Fundos", "B", "1201"),
        // Without a number no address is whole.
        PropertyData {
            number: None,
            ..at("", "Fundos", "B", "1201")
        },
        PropertyData {
            number: None,
            ..at("", "Fundos", "B", "1201")
        },
        flat(),
        flat(),
    ] {
        ids.push(scene.register(data).await.record().id);
    }
    let numbered = "UPDATE properties.properties SET registry_number = '\\x01', \
                    registry_number_hash = '\\x02' WHERE id = ANY ($1)";
    let numbered = sqlx::query(numbered).bind(vec![ids[4], ids[7]]);
    numbered.execute(&pool).await.unwrap();
    let bia = scene.of_another_account();
    let theirs = bia.register(at("10", "Fundos", "B", "1201")).await;

    let pairs = async |scene: &Scene, ids: &[Uuid]| {
        let found = scene.repository.list_repeated(scene.seen(), ids).await;
        let pairs = found.unwrap().into_iter().map(|(of, other)| (of, other.id));
        let mut pairs: Vec<_> = pairs.collect();
        pairs.sort_unstable();
        pairs
    };
    let both = |one: usize, other: usize| [(ids[one], ids[other]), (ids[other], ids[one])];
    let mut expected = [both(0, 1), both(4, 7)].concat();
    expected.sort_unstable();
    assert_eq!(pairs(&scene, &ids).await, expected);
    assert_eq!(pairs(&scene, &ids[..1]).await, [(ids[0], ids[1])]);
    assert!(pairs(&bia, &[theirs.record().id]).await.is_empty());
    assert!(pairs(&bia, &ids).await.is_empty());

    let marked = async || {
        let only = PropertyFilter {
            may_be_repeated: true,
            ..everything()
        };
        let page = PageRequest::default();
        let (rows, total) = scene
            .repository
            .list(scene.seen(), &only, page)
            .await
            .unwrap();
        let mut found: Vec<_> = rows.iter().map(|row| row.property.record().id).collect();
        assert_eq!(found.len() as u64, total);
        found.sort_unstable();
        found
    };
    let mut every = [0, 1, 4, 7].map(|index: usize| ids[index]);
    every.sort_unstable();
    assert_eq!(marked().await, every);

    // A removed one is not another one.
    let removed = scene.find(ids[1]).await.unwrap().property;
    scene.touch(HistoryKind::Removed, &removed).await;
    let mut left = [ids[4], ids[7]];
    left.sort_unstable();
    assert_eq!(marked().await, left);
    assert!(pairs(&scene, &ids[..1]).await.is_empty());
}

/// A town may have one postal code for all its streets.
#[sqlx::test(migrations = false)]
async fn the_street_tells_two_apart_only_in_a_town_with_one_postal_code(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let at = |street: Option<&str>| PropertyData {
        zip_code: text("74000000"),
        number: text("10"),
        street: street.map(String::from),
        ..flat()
    };
    let mut ids = Vec::new();
    for street in [
        Some("Rua São João"),
        Some("RUA SAO JOAO"),
        Some("Rua do Sol"),
    ] {
        ids.push(scene.register(at(street)).await.record().id);
    }
    let marked = async || {
        let only = PropertyFilter {
            may_be_repeated: true,
            ..everything()
        };
        let page = PageRequest::default();
        let listed = scene.repository.list(scene.seen(), &only, page).await;
        let (rows, total) = listed.unwrap();
        let found: Vec<_> = rows.iter().map(|row| row.property.record().id).collect();
        assert_eq!(found.len() as u64, total);
        let pairs = scene.repository.list_repeated(scene.seen(), &ids).await;
        let mut of: Vec<_> = pairs.unwrap().into_iter().map(|(of, _)| of).collect();
        of.dedup();
        assert!(of.iter().all(|id| found.contains(id)));
        found.len()
    };
    assert_eq!(marked().await, 2);
    let warned = async |street: Option<&str>| {
        let address = PropertyAddress {
            zip_code: "74000000".into(),
            number: "10".into(),
            street: street.map(String::from),
            complement: None,
            block: None,
            unit: None,
        };
        let found = scene.repository.list_matches(scene.seen(), &address, None);
        found.await.unwrap().len()
    };
    for (street, expected) in [
        (Some("rua sao joao"), 2),
        (Some("Rua do Sol"), 1),
        (Some("Rua da Lua"), 0),
        (None, 3),
    ] {
        assert_eq!(warned(street).await, expected, "{street:?}");
    }
    // One without a street may be any of them.
    scene.register(at(None)).await;
    assert_eq!(marked().await, 4);

    // This postal code is of one street, whatever each person called it.
    for street in ["R. das Flores", "Rua das Flores"] {
        let data = PropertyData {
            zip_code: text("74000010"),
            ..at(Some(street))
        };
        scene.register(data).await;
    }
    assert_eq!(marked().await, 6);
    let address = PropertyAddress {
        zip_code: "74000010".into(),
        number: "10".into(),
        street: text("Rua Flores"),
        complement: None,
        block: None,
        unit: None,
    };
    let found = scene.repository.list_matches(scene.seen(), &address, None);
    assert_eq!(found.await.unwrap().len(), 2);
}

#[sqlx::test(migrations = false)]
async fn each_one_tells_of_at_most_five_others(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let mut ids = Vec::new();
    for _ in 0..7 {
        let data = PropertyData {
            zip_code: text("74000000"),
            number: text("10"),
            ..flat()
        };
        ids.push(scene.register(data).await.record().id);
    }
    let found = scene.repository.list_repeated(scene.seen(), &ids).await;
    let found = found.unwrap();
    for id in ids {
        assert_eq!(found.iter().filter(|(of, _)| *of == id).count(), 5);
    }
}
