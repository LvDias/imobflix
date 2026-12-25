use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::departure_package::request::kept_by_rental;
use super::departure_requests::was_never_answered;
use super::owned_properties::{OwnedProperties, PropertyArrival};
use crate::application::ports::Member;
use crate::application::repositories::traits::{
    ArrivedPropertyFiles, ArrivingProperty, ArrivingPropertyPhoto, Departed,
    PropertyArrivalRepository, PropertyFileArriving,
};
use crate::enterprise::value_objects::original_term;

pub struct PostgresPropertyArrivalRepository {
    pool: PgPool,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresPropertyArrivalRepository {
    pub fn new(pool: PgPool, properties: Arc<dyn OwnedProperties>) -> Self {
        Self { pool, properties }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum There {
    OnTheWay,
    /// The record they have now, after any merge.
    Linked(Uuid),
    /// Or lost in a restore, and will not arrive any more.
    Removed,
    Erased,
    /// Erased only because nobody answered.
    Silent,
}

#[derive(sqlx::FromRow)]
struct ThereRow {
    contact_id: Uuid,
    is_lost: bool,
    was_erased: bool,
    was_silent: bool,
    is_packaged: bool,
    has_arrived: bool,
    has_arrival: bool,
    record_id: Option<Uuid>,
    is_anonymized: Option<bool>,
    is_removed: Option<bool>,
}

impl ThereRow {
    fn there(&self) -> There {
        if self.was_silent {
            return There::Silent;
        }
        if self.was_erased || self.is_anonymized == Some(true) {
            return There::Erased;
        }
        if self.is_lost && !self.is_packaged {
            return There::Removed;
        }
        if !self.is_packaged || !self.has_arrived {
            return There::OnTheWay;
        }
        match (self.record_id, self.is_removed) {
            (Some(id), Some(false)) => There::Linked(id),
            (Some(_), _) => There::Removed,
            (None, _) if !self.has_arrival => There::Removed,
            (None, _) => There::OnTheWay,
        }
    }
}

/// Who is erased in the agency keeps the package they left with, and what counts is that one. Who a rental still keeps
/// has none yet, or one with everything: only of who was lost in a restore the answer is what says it.
async fn where_are(
    conn: &mut PgConnection,
    property: &ArrivingProperty,
    workspace_id: Uuid,
    people: &[Uuid],
) -> Result<Vec<(Uuid, There)>, UseCaseError> {
    let was_silent = was_never_answered("k");
    let rows: Vec<ThereRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT person.id AS contact_id, c.id IS NULL AS is_lost, k.id IS NOT NULL AS is_packaged, \
         k.arrived_at IS NOT NULL AS has_arrived, \
         EXISTS (SELECT FROM customers.arrivals any_account WHERE any_account.package_id = k.id) AS has_arrival, \
         CASE WHEN k.id IS NOT NULL THEN k.erased_at IS NOT NULL ELSE c.anonymized_at IS NOT NULL \
         OR (c.id IS NULL AND EXISTS (SELECT FROM customers.departure_requests r WHERE r.workspace_id = $1 \
         AND r.departure_id = $2 AND r.contact_id = person.id AND r.kind = 'erasure' AND r.block IS NULL \
         AND r.document_id IS NULL AND r.answer = 'done')) END AS was_erased, {was_silent} AS was_silent, \
         kept.id AS record_id, kept.anonymized_at IS NOT NULL AS is_anonymized, kept.deleted_at IS NOT NULL AS is_removed \
         FROM unnest($3::uuid[]) AS person (id) \
         LEFT JOIN customers.contacts c ON c.workspace_id = $1 AND c.id = person.id \
         LEFT JOIN LATERAL (SELECT k.id, k.workspace_id, k.departure_id, k.contact_id, k.arrived_at, k.erased_at FROM customers.departure_packages k WHERE k.departure_id = $2 \
         AND k.contact_id IN (person.id, c.merged_into_id) ORDER BY k.contact_id = person.id DESC LIMIT 1) k ON true \
         LEFT JOIN customers.arrivals a ON a.workspace_id = $4 AND a.package_id = k.id \
         LEFT JOIN customers.contacts own ON own.workspace_id = $4 AND own.id = a.contact_id \
         LEFT JOIN customers.contacts kept ON kept.workspace_id = $4 AND kept.id = coalesce(own.merged_into_id, own.id) \
         ORDER BY person.id"
    )))
    .bind(property.workspace_id)
    .bind(property.departure_id)
    .bind(people)
    .bind(workspace_id)
    .fetch_all(conn)
    .await?;
    let found: HashMap<Uuid, There> = rows
        .iter()
        .map(|row| (row.contact_id, row.there()))
        .collect();
    let there = |id: &Uuid| found.get(id).copied().unwrap_or(There::OnTheWay);
    Ok(people.iter().map(|id| (*id, there(id))).collect())
}

/// Alone, or with others who were erased too: the property would bring an address that they asked to erase.
fn was_erased_with(people: &[(Uuid, bool)], there: &[(Uuid, There)]) -> bool {
    let owners = people.iter().filter(|(_, is_owner)| *is_owner);
    let mut owners = owners.peekable();
    owners.peek().is_some() && owners.all(|(id, _)| there.contains(&(*id, There::Erased)))
}

/// Every owner is gone, and nobody said yes for one of them: what becomes of the property is not decided [to confirm].
fn is_undecided(people: &[(Uuid, bool)], there: &[(Uuid, There)]) -> bool {
    let owners = |what: There| {
        let there = there.iter();
        there
            .filter(move |(id, now)| *now == what && people.contains(&(*id, true)))
            .count()
    };
    let silent = owners(There::Silent);
    let all = people.iter().filter(|(_, is_owner)| *is_owner).count();
    silent > 0 && silent + owners(There::Erased) == all
}

fn ids_of(people: &[(Uuid, bool)]) -> Vec<Uuid> {
    people.iter().map(|(id, _)| *id).collect()
}

fn changed() -> UseCaseError {
    UseCaseError::Conflict("property".into())
}

#[async_trait]
impl PropertyArrivalRepository for PostgresPropertyArrivalRepository {
    async fn waiting(&self) -> Result<Vec<ArrivingProperty>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let mut waiting = self.properties.list_arriving(&mut conn).await?;
        let departures: Vec<Uuid> = waiting.iter().map(|one| one.departure_id).collect();
        let left: Vec<(Uuid, Uuid)> =
            sqlx::query_as("SELECT id, user_id FROM customers.departures WHERE id = ANY ($1)")
                .bind(departures)
                .fetch_all(&mut *conn)
                .await?;
        let left: HashMap<Uuid, Uuid> = left.into_iter().collect();
        waiting.retain_mut(|one| match left.get(&one.departure_id) {
            Some(user_id) => {
                one.user_id = *user_id;
                true
            }
            None => false,
        });
        Ok(waiting)
    }

    async fn papers(
        &self,
        property: &ArrivingProperty,
        workspace_id: Uuid,
    ) -> Result<Option<Vec<PropertyFileArriving>>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let package_id = property.package_id;
        let people = self.properties.package_people(&mut tx, package_id).await?;
        let there = where_are(&mut tx, property, workspace_id, &ids_of(&people)).await?;
        // It is erased and not copied, whoever is still on the way.
        if was_erased_with(&people, &there) {
            return Ok(Some(Vec::new()));
        }
        // It waits, and who was erased does not wait with it.
        if is_undecided(&people, &there) || there.iter().any(|(_, there)| *there == There::OnTheWay)
        {
            let has_erased = there
                .iter()
                .any(|(_, there)| matches!(there, There::Erased | There::Silent));
            return Ok(has_erased.then(Vec::new));
        }
        self.properties.open_account(&mut tx, workspace_id).await?;
        let papers = self
            .properties
            .papers_to_arrive(&mut tx, package_id)
            .await?;
        tx.commit().await?;
        Ok(Some(papers))
    }

    async fn arrive(
        &self,
        property: &ArrivingProperty,
        workspace_id: Uuid,
        broker: &Member,
        papers: &[PropertyFileArriving],
        now: OffsetDateTime,
    ) -> Result<ArrivedPropertyFiles, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let package_id = property.package_id;
        let people = self.properties.package_people(&mut tx, package_id).await?;
        let ids = ids_of(&people);
        // Who left may erase one of them at this moment, and holds the customer first.
        sqlx::query(
            "SELECT FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2) \
             ORDER BY id FOR NO KEY UPDATE",
        )
        .bind(property.workspace_id)
        .bind(&ids)
        .execute(&mut *tx)
        .await?;
        if !self.properties.hold_package(&mut tx, package_id).await? {
            let unused = papers.iter().map(|file| file.new_key.clone()).collect();
            return Ok(ArrivedPropertyFiles {
                unused,
                delivered: Vec::new(),
            });
        }
        // The people of a package only change while it is held.
        if self.properties.package_people(&mut tx, package_id).await? != people {
            return Err(changed());
        }
        let seen = where_are(&mut tx, property, workspace_id, &ids).await?;
        let records: Vec<Uuid> = seen
            .iter()
            .filter_map(|(_, there)| match there {
                There::Linked(id) => Some(*id),
                _ => None,
            })
            .collect();
        sqlx::query(
            "SELECT FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2) ORDER BY id FOR SHARE",
        )
        .bind(workspace_id)
        .bind(&records)
        .execute(&mut *tx)
        .await?;
        // Another query after the lock: one that was merged, erased or removed meanwhile is seen now. A record that
        // was not held is only there after a merge, and the next round follows it.
        let there = where_are(&mut tx, property, workspace_id, &ids).await?;
        let (is_undecided, is_erased) = (
            is_undecided(&people, &there),
            was_erased_with(&people, &there),
        );
        let (mut gone, mut keeps_an_owner) = (Vec::new(), false);
        for (contact_id, there) in &there {
            if *there != There::Erased && (*there != There::Silent || is_undecided) {
                continue;
            }
            let departed = Departed {
                workspace_id: property.workspace_id,
                departure_id: property.departure_id,
                contact_id: *contact_id,
            };
            let kept = kept_by_rental(&mut tx, self.properties.as_ref(), departed, now).await?;
            match kept {
                None => gone.push(departed),
                Some(_) => keeps_an_owner |= people.contains(&(*contact_id, true)),
            }
        }
        if is_erased && !keeps_an_owner {
            let delivered = self
                .properties
                .erase_package(&mut tx, package_id, now)
                .await?;
            tx.commit().await?;
            let unused = papers.iter().map(|file| file.new_key.clone()).collect();
            return Ok(ArrivedPropertyFiles { unused, delivered });
        }
        if is_erased || is_undecided || there.iter().any(|(_, there)| *there == There::OnTheWay) {
            let mut delivered = Vec::new();
            for departed in gone {
                let properties = self.properties.as_ref();
                let files = properties.erase_from_packages(&mut tx, departed, true, now);
                delivered.extend(files.await?);
            }
            tx.commit().await?;
            let unused = papers.iter().map(|file| file.new_key.clone()).collect();
            return Ok(ArrivedPropertyFiles { unused, delivered });
        }
        let mut linked = Vec::new();
        for (id, there) in &there {
            match there {
                There::OnTheWay => {}
                There::Linked(record) if !records.contains(record) => return Err(changed()),
                There::Linked(record) => linked.push((*id, *record)),
                There::Removed | There::Erased | There::Silent => {}
            }
        }
        let arrival = PropertyArrival {
            property,
            workspace_id,
            broker,
            linked: &linked,
            papers,
            now,
        };
        let arrived = self.properties.arrive(&mut tx, arrival).await?;
        tx.commit().await?;
        Ok(arrived)
    }

    async fn photos(&self, property: &ArrivingProperty) -> Result<Vec<Uuid>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let photos = self
            .properties
            .photos_to_arrive(&mut conn, property.package_id);
        photos.await
    }

    async fn photo(
        &self,
        photo: ArrivingPropertyPhoto,
    ) -> Result<Vec<PropertyFileArriving>, UseCaseError> {
        // Only looks, and lets go of what it held before the files are copied.
        let mut tx = self.pool.begin().await?;
        let files = self.properties.photo_to_arrive(&mut tx, photo).await?;
        tx.rollback().await?;
        Ok(files)
    }

    async fn arrive_photo(
        &self,
        photo: ArrivingPropertyPhoto,
        copied: &[PropertyFileArriving],
        now: OffsetDateTime,
    ) -> Result<ArrivedPropertyFiles, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let arrived = self
            .properties
            .arrive_photo(&mut tx, photo, copied, now)
            .await?;
        tx.commit().await?;
        Ok(arrived)
    }

    async fn give_up(&self, file_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let decided_until = original_term::loss_decided_until(now);
        let is_given_up = self
            .properties
            .give_up_file(&mut tx, file_id, decided_until, now)
            .await?;
        tx.commit().await?;
        Ok(is_given_up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_is_erased_only_with_all_of_its_owners() {
        let [ana, bia, rui] = [1, 2, 3].map(Uuid::from_u128);
        let people = [(ana, true), (bia, true), (rui, false)];
        let erased = |ids: &[Uuid]| {
            let there = |id| match ids.contains(&id) {
                true => (id, There::Erased),
                false => (id, There::Removed),
            };
            [ana, bia, rui].map(there)
        };
        assert!(was_erased_with(&people, &erased(&[ana, bia])));
        // One of them only removed there, and one who is not an owner.
        assert!(!was_erased_with(&people, &erased(&[ana, rui])));
        // Nobody owned it.
        assert!(!was_erased_with(&[(rui, false)], &erased(&[ana, bia, rui])));
    }

    #[test]
    fn a_property_waits_when_an_owner_never_answered_and_none_is_left() {
        let [ana, bia, rui] = [1, 2, 3].map(Uuid::from_u128);
        let people = [(ana, true), (bia, true), (rui, false)];
        let undecided = |of_ana, of_bia, of_rui| {
            is_undecided(&people, &[(ana, of_ana), (bia, of_bia), (rui, of_rui)])
        };
        assert!(undecided(There::Silent, There::Erased, There::Removed));
        assert!(undecided(There::Silent, There::Silent, There::Removed));
        assert!(!undecided(There::Erased, There::Erased, There::Silent));
        assert!(!undecided(
            There::Silent,
            There::Linked(bia),
            There::Removed
        ));
    }
}
