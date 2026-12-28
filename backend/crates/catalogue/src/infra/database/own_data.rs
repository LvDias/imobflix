use std::collections::BTreeMap;

use shared_kernel::{UseCaseError, clock};
use sqlx::{AssertSqlSafe, FromRow, PgPool, Row};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::super::http::request::requests as address_requests;
use super::postgres_request_repository::COLUMNS;
use crate::application::ports::Broker;
use crate::context::CatalogueContext;
use crate::enterprise::entities::{AddressRequest, EndCause, creci_written};

/// What one person did in the catalogue, by its memberships. Each line has the member, for who asks to name the account.
pub struct OwnCatalogue {
    pub participations: Vec<OwnParticipation>,
    pub readings: Vec<OwnReading>,
    pub requests: Vec<OwnRequest>,
}

#[derive(FromRow)]
pub struct OwnParticipation {
    pub member_id: Uuid,
    pub partner_whatsapp: String,
    pub rules_version: i16,
    pub rules_accepted_at: OffsetDateTime,
}

#[derive(FromRow)]
pub struct OwnReading {
    pub member_id: Uuid,
    pub offer_id: Uuid,
    pub first_read_at: OffsetDateTime,
}

/// Only the columns of criterion 28 for the side of the person.
pub struct OwnRequest {
    pub member_id: Uuid,
    /// It asked. Otherwise, it answered.
    pub is_asker: bool,
    pub property_code: i32,
    /// Professional name and CRECI. `None` for a captor whom the list of the person does not name now.
    pub other_side: Option<String>,
    /// Of who asked, only for the captor and while the request is live.
    pub asker_whatsapp: Option<String>,
    pub reason: &'static str,
    pub status: &'static str,
    pub end_cause: Option<&'static str>,
    pub asked_at: OffsetDateTime,
    pub answered_at: Option<OffsetDateTime>,
    pub released_until: Option<Date>,
    pub ended_at: Option<OffsetDateTime>,
    /// Only for the captor.
    pub owner_agreed_version: Option<i16>,
    pub opened_on: Vec<Date>,
}

/// `member_ids`: the memberships of the person now, and no other.
pub async fn own_catalogue(
    context: &CatalogueContext,
    member_ids: &[Uuid],
) -> Result<OwnCatalogue, UseCaseError> {
    let pool = &context.pool;
    let participations = sqlx::query_as(
        "SELECT rules_accepted_by_member_id AS member_id, partner_whatsapp, rules_version, rules_accepted_at \
         FROM catalogue.participants WHERE rules_accepted_by_member_id = ANY ($1) ORDER BY rules_accepted_at",
    );
    let readings = sqlx::query_as(
        "SELECT member_id, offer_id, first_read_at FROM catalogue.readings \
         WHERE member_id = ANY ($1) ORDER BY first_read_at",
    );
    Ok(OwnCatalogue {
        participations: participations.bind(member_ids).fetch_all(pool).await?,
        readings: readings.bind(member_ids).fetch_all(pool).await?,
        requests: requests(context, pool, member_ids).await?,
    })
}

async fn requests(
    context: &CatalogueContext,
    pool: &PgPool,
    member_ids: &[Uuid],
) -> Result<Vec<OwnRequest>, UseCaseError> {
    let sql = format!(
        "SELECT r.asked_by_member_id, r.owner_agreed_version, {COLUMNS} FROM catalogue.address_requests r \
         WHERE r.asked_by_member_id = ANY ($1) OR r.answered_by_member_id = ANY ($1) ORDER BY r.asked_at"
    );
    let rows = sqlx::query(AssertSqlSafe(sql)).bind(member_ids);
    let rows = rows.fetch_all(pool).await?;
    // Of the accounts of the person, the offers that each one asked about.
    let mut asked: BTreeMap<Uuid, Vec<Uuid>> = BTreeMap::new();
    for row in &rows {
        let asker: Option<Uuid> = row.try_get("asked_by_member_id")?;
        let account: Option<Uuid> = row.try_get("asker_workspace_id")?;
        if let (Some(account), true) = (account, asker.is_some_and(|id| member_ids.contains(&id))) {
            asked
                .entry(account)
                .or_default()
                .push(row.try_get("offer_id")?);
        }
    }
    let list = address_requests(context);
    let mut captors = BTreeMap::new();
    for (account, offer_ids) in &asked {
        let named = list.captors_named_to(*account, offer_ids).await?;
        captors.extend(
            named
                .into_iter()
                .map(|(offer_id, captor)| ((*account, offer_id), captor)),
        );
    }
    let read = rows.iter().map(AddressRequest::from_row);
    let read = read.collect::<Result<Vec<_>, _>>()?;
    let same = list.with_numbers_of_now(&read).await?;
    let mut requests = Vec::new();
    for (row, request) in rows.iter().zip(read) {
        let asker: Option<Uuid> = row.try_get("asked_by_member_id")?;
        let owner_agreed_version: Option<i16> = row.try_get("owner_agreed_version")?;
        let mut request = request.at(clock::now());
        if !same.contains(&request.id) {
            request.asker_whatsapp = None;
        }
        let captor = request.asker_workspace_id;
        let captor = captor.and_then(|account| captors.get(&(account, request.offer_id)));
        // A person with two accounts may be on both sides.
        for (member_id, is_asker) in [(asker, true), (request.answered_by_member_id, false)] {
            if let Some(member_id) = member_id.filter(|id| member_ids.contains(id)) {
                let owner_agreed_version = owner_agreed_version.filter(|_| !is_asker);
                requests.push(OwnRequest {
                    owner_agreed_version,
                    ..of_side(&request, member_id, is_asker, captor)
                });
            }
        }
    }
    Ok(requests)
}

fn of_side(
    request: &AddressRequest,
    member_id: Uuid,
    is_asker: bool,
    captor: Option<&Broker>,
) -> OwnRequest {
    let captor = || {
        let captor = captor?;
        let creci = &captor.creci;
        let creci = creci_written(creci.state(), creci.number(), captor.is_company);
        Some(format!("{} · CRECI {creci}", captor.professional_name))
    };
    let asker = || format!("{} · CRECI {}", request.asker_name, request.asker_creci);
    // Any other cause is news of the captor or of the owner.
    let may_know =
        |cause: &EndCause| !is_asker || matches!(cause, EndCause::Restore | EndCause::Date);
    OwnRequest {
        member_id,
        is_asker,
        property_code: request.property_code,
        other_side: if is_asker { captor() } else { Some(asker()) },
        asker_whatsapp: request.asker_whatsapp.clone().filter(|_| !is_asker),
        reason: request.reason.as_str(),
        status: request.status.as_str(),
        end_cause: request.end_cause.filter(may_know).map(EndCause::as_str),
        asked_at: request.asked_at,
        answered_at: request.answered_at,
        released_until: request.released_until,
        ended_at: request.ended_at,
        owner_agreed_version: None,
        opened_on: request.opened_on.clone(),
    }
}
