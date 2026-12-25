//! What the customers need of the rentals that a person is in.

use shared_kernel::UseCaseError;
use sqlx::{AssertSqlSafe, PgConnection};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::entities::{Rental, RentalFee, property_code};
use crate::enterprise::value_objects::RentalRole;
use crate::infra::database::postgres_rental_month_repository::read_ledger;
use crate::infra::database::postgres_rental_repository::{read, select};

const MINE: &str = "EXISTS (SELECT 1 FROM properties.rental_parties mine WHERE mine.workspace_id = r.workspace_id \
     AND mine.rental_id = r.id AND mine.contact_id = $2)";

/// Also who left the contract. It gives no right to read the rest of it: only what was paid to them.
const RECEIVED: &str = "EXISTS (SELECT 1 FROM properties.rental_month_records paid WHERE paid.workspace_id = r.workspace_id \
     AND paid.rental_id = r.id AND paid.contact_id = $2)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RentalLink {
    Party,
    /// Left the contract after receiving a transfer.
    PaidLandlord,
    /// The only owner of a property that is rented without them.
    LastOwner,
}

/// Nothing about the other parties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyRental {
    pub link: RentalLink,
    pub property_id: Uuid,
    pub code: String,
    pub is_property_removed: bool,
    pub ends_on: Option<Date>,
    /// None while it is in force, whatever its dates say.
    pub ended_on: Option<Date>,
}

/// Without the name of the file, which may have the one of another party.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyRentalFile {
    pub id: Uuid,
    pub property_id: Uuid,
    pub code: String,
    pub is_property_removed: bool,
    pub kind: String,
    pub sent_at: OffsetDateTime,
    /// Of the rental.
    pub ended_on: Option<Date>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyAdjustment {
    pub starts_on: Date,
    pub old_rent_cents: i64,
    pub new_rent_cents: i64,
    pub percentage: Option<String>,
}

/// What only a landlord reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandlordTerms {
    pub rent_receiver: Option<String>,
    pub fee_cents: Option<i64>,
    pub fee_percentage: Option<String>,
    pub fee_base: Option<String>,
    pub transfer_day: Option<i16>,
    pub brokerage_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyRentalData {
    pub property_code: String,
    pub is_property_removed: bool,
    pub roles: Vec<String>,
    pub kind: String,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
    pub ended_on: Option<Date>,
    /// Before any adjustment.
    pub rent_cents: i64,
    pub adjustments: Vec<PartyAdjustment>,
    /// Written by hand, as the reason of the ending: it may speak of another party.
    pub has_adjustment_index: bool,
    pub next_adjustment_on: Option<Date>,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax_cents: Option<i64>,
    pub due_day: i16,
    pub guarantee: Option<String>,
    pub guarantee_ends_on: Option<Date>,
    pub agreed_penalty_cents: Option<i64>,
    pub penalty_cents: Option<i64>,
    /// The text may speak of another party.
    pub has_ending_reason: bool,
    pub landlord: Option<LandlordTerms>,
}

/// A rental where nothing more can be recorded once the person is erased, and that still has money of
/// somebody.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRental {
    /// Otherwise the property is emptied with the person, its only owner, and the money is of others.
    pub is_party: bool,
    pub property_id: Uuid,
    pub code: String,
    pub is_property_removed: bool,
    pub has_money_to_transfer: bool,
    pub has_excess_to_return: bool,
}

#[derive(sqlx::FromRow)]
struct PendingRentalRow {
    id: Uuid,
    is_party: bool,
    property_id: Uuid,
    code_number: i32,
    is_property_removed: bool,
}

#[derive(sqlx::FromRow)]
struct PartyRentalRow {
    is_party: bool,
    was_paid: bool,
    property_id: Uuid,
    code_number: i32,
    is_property_removed: bool,
    ends_on: Option<Date>,
    ended_on: Option<Date>,
}

#[derive(sqlx::FromRow)]
struct PartyRentalFileRow {
    id: Uuid,
    property_id: Uuid,
    code_number: i32,
    is_property_removed: bool,
    kind: String,
    created_at: OffsetDateTime,
    ended_on: Option<Date>,
}

fn landlord_terms(rental: &Rental) -> LandlordTerms {
    let terms = &rental.record().terms;
    let management = terms.management.as_ref();
    let (fee_cents, fee_percentage, fee_base) = match management.and_then(|one| one.fee) {
        Some(RentalFee::Amount(cents)) => (Some(cents), None, None),
        Some(RentalFee::Percentage(percentage, base)) => (
            None,
            Some(percentage.normalize().to_string()),
            Some(base.as_str().to_owned()),
        ),
        None => (None, None, None),
    };
    LandlordTerms {
        rent_receiver: management.map(|one| one.rent_receiver.as_str().to_owned()),
        fee_cents,
        fee_percentage,
        fee_base,
        transfer_day: management.and_then(|one| one.transfer_day),
        brokerage_cents: terms.brokerage_cents,
    }
}

/// Also of removed properties, and of the ones that the person does not own any more. Who left the
/// contract and has a transfer has it too, and so does the only owner of a property with a rental in
/// force: without an owner nobody could end it.
pub async fn list_party_rentals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<PartyRental>, UseCaseError> {
    let rows: Vec<PartyRentalRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT {MINE} AS is_party, {RECEIVED} AS was_paid, p.id AS property_id, p.code_number, \
             p.deleted_at IS NOT NULL AS is_property_removed, r.ends_on, r.ended_on \
             FROM properties.rentals r JOIN properties.properties p \
             ON p.workspace_id = r.workspace_id AND p.id = r.property_id \
             WHERE r.workspace_id = $1 AND ({MINE} OR {RECEIVED} OR r.ended_on IS NULL \
             AND EXISTS (SELECT 1 FROM properties.owners o WHERE o.workspace_id = $1 \
             AND o.property_id = p.id AND o.contact_id = $2) \
             AND NOT EXISTS (SELECT 1 FROM properties.owners o WHERE o.workspace_id = $1 \
             AND o.property_id = p.id AND o.contact_id <> $2)) \
             ORDER BY p.code_number, r.starts_on, r.id"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let rentals = rows.into_iter().map(|row| PartyRental {
        link: match (row.is_party, row.was_paid) {
            (true, _) => RentalLink::Party,
            (false, true) => RentalLink::PaidLandlord,
            (false, false) => RentalLink::LastOwner,
        },
        property_id: row.property_id,
        code: property_code(row.code_number),
        is_property_removed: row.is_property_removed,
        ends_on: row.ends_on,
        ended_on: row.ended_on,
    });
    Ok(rentals.collect())
}

/// Whether there is something to transfer, and something to return.
async fn pending_money(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    rental_id: Uuid,
) -> Result<[bool; 2], UseCaseError> {
    let ledger = read_ledger(conn, workspace_id, rental_id).await?;
    let stored = ledger.map(|ledger| ledger.stored).unwrap_or_default();
    let balances: Vec<_> = stored.iter().map(|sheet| sheet.account.balance()).collect();
    Ok([
        balances.iter().any(|one| one.to_transfer_cents > 0),
        balances.iter().any(|one| one.excess_cents > 0),
    ])
}

/// Without the rentals that already lost somebody, which take nothing more.
pub async fn list_pending_rentals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<PendingRental>, UseCaseError> {
    let rows: Vec<PendingRentalRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT r.id, {MINE} AS is_party, p.id AS property_id, p.code_number, \
         p.deleted_at IS NOT NULL AS is_property_removed \
         FROM properties.rentals r JOIN properties.properties p \
         ON p.workspace_id = r.workspace_id AND p.id = r.property_id \
         WHERE r.workspace_id = $1 AND r.anonymized_parties = 0 AND p.anonymized_at IS NULL \
         AND EXISTS (SELECT 1 FROM properties.rental_months m \
         WHERE m.workspace_id = r.workspace_id AND m.rental_id = r.id) \
         AND ({MINE} OR EXISTS (SELECT 1 FROM properties.owners o WHERE o.workspace_id = $1 \
         AND o.property_id = p.id AND o.contact_id = $2) \
         AND NOT EXISTS (SELECT 1 FROM properties.owners o WHERE o.workspace_id = $1 \
         AND o.property_id = p.id AND o.contact_id <> $2)) \
         ORDER BY p.code_number, r.starts_on, r.id"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut pending = Vec::new();
    for row in rows {
        let [has_money_to_transfer, has_excess_to_return] =
            pending_money(conn, workspace_id, row.id).await?;
        if has_money_to_transfer || has_excess_to_return {
            pending.push(PendingRental {
                is_party: row.is_party,
                property_id: row.property_id,
                code: property_code(row.code_number),
                is_property_removed: row.is_property_removed,
                has_money_to_transfer,
                has_excess_to_return,
            });
        }
    }
    Ok(pending)
}

/// They have the documents of every party, and may speak of who left the contract.
pub async fn list_party_rental_files(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<PartyRentalFile>, UseCaseError> {
    let rows: Vec<PartyRentalFileRow> =
        sqlx::query_as(AssertSqlSafe(format!(
            "SELECT f.id, f.kind, f.created_at, r.ended_on, p.id AS property_id, p.code_number, \
             p.deleted_at IS NOT NULL AS is_property_removed \
             FROM properties.rental_files f JOIN properties.rentals r \
             ON r.workspace_id = f.workspace_id AND r.id = f.rental_id \
             JOIN properties.properties p ON p.workspace_id = r.workspace_id AND p.id = r.property_id \
             WHERE r.workspace_id = $1 AND ({MINE} OR {RECEIVED}) ORDER BY p.code_number, f.created_at, f.id"
        )))
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_all(conn)
        .await?;
    let files = rows.into_iter().map(|row| PartyRentalFile {
        id: row.id,
        property_id: row.property_id,
        code: property_code(row.code_number),
        is_property_removed: row.is_property_removed,
        kind: row.kind,
        sent_at: row.created_at,
        ended_on: row.ended_on,
    });
    Ok(files.collect())
}

/// Nothing about another party, not even that there is one.
pub async fn export_party_rentals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<PartyRentalData>, UseCaseError> {
    let sql = format!("{} ORDER BY p.code_number, r.starts_on, r.id", select(MINE));
    let rows = sqlx::query_as(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_all(&mut *conn)
        .await?;
    let rentals = read(conn, workspace_id, rows).await?;
    let exported = rentals.into_iter().map(|(property, rental)| {
        let record = rental.record();
        let terms = &record.terms;
        let ending = record.ending.as_ref();
        let penalty = ending.and_then(|ending| ending.penalty);
        let roles: Vec<RentalRole> = terms
            .parties()
            .filter_map(|(role, id)| (id == contact_id).then_some(role))
            .collect();
        let adjustments = record.adjustments.iter().map(|one| PartyAdjustment {
            starts_on: one.starts_on,
            old_rent_cents: one.old_rent_cents,
            new_rent_cents: one.new_rent_cents,
            percentage: one.percentage.map(|percentage| percentage.to_string()),
        });
        PartyRentalData {
            property_code: property.code,
            is_property_removed: property.is_removed,
            kind: terms.kind.as_str().to_owned(),
            starts_on: terms.starts_on,
            ends_on: terms.ends_on,
            ended_on: ending.map(|ending| ending.ended_on),
            rent_cents: terms.rent_cents,
            adjustments: adjustments.collect(),
            has_adjustment_index: terms.adjustment_index.is_some(),
            next_adjustment_on: terms.next_adjustment_on,
            condominium_fee_cents: terms.condominium_fee_cents,
            property_tax_cents: terms.property_tax_cents,
            due_day: terms.due_day,
            guarantee: terms.guarantee.map(|one| one.as_str().to_owned()),
            guarantee_ends_on: terms.guarantee_ends_on,
            agreed_penalty_cents: penalty.map(|[agreed, _]| agreed),
            penalty_cents: penalty.map(|[_, in_proportion]| in_proportion),
            has_ending_reason: ending.is_some_and(|ending| ending.reason.is_some()),
            landlord: roles
                .contains(&RentalRole::Landlord)
                .then(|| landlord_terms(&rental)),
            roles: roles.iter().map(|role| role.as_str().to_owned()).collect(),
        }
    });
    Ok(exported.collect())
}

/// The transfers go too, also the ones of who already left the contract. The answer is the properties
/// whose rental changed. The caller holds them.
pub(super) async fn move_party(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    [kept, removed]: [Uuid; 2],
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "WITH gone AS (DELETE FROM properties.rental_parties WHERE workspace_id = $1 AND contact_id = $3 \
         RETURNING rental_id, role), \
         kept AS (INSERT INTO properties.rental_parties (workspace_id, rental_id, contact_id, role) \
         SELECT $1, rental_id, $2, role FROM gone ON CONFLICT DO NOTHING), \
         paid AS (UPDATE properties.rental_month_records SET contact_id = $2 \
         WHERE workspace_id = $1 AND contact_id = $3 RETURNING rental_id) \
         UPDATE properties.rentals SET version = version + 1 WHERE workspace_id = $1 \
         AND id IN (SELECT rental_id FROM gone UNION SELECT rental_id FROM paid) RETURNING property_id",
    )
    .bind(workspace_id)
    .bind(kept)
    .bind(removed)
    .fetch_all(conn)
    .await?)
}

#[derive(Default)]
pub(super) struct ErasedParty {
    /// Whose rental changed.
    pub property_ids: Vec<Uuid>,
    pub file_ids: Vec<Uuid>,
    pub storage_keys: Vec<String>,
}

/// The rental stays, with its values and history, because it is of the others too. What was typed by
/// hand, and the files, may speak of who left, and go with the first one. The transfers lose to whom
/// they were. Who had already left the contract does not close the rental. The caller holds the
/// properties, and already saw that no rental keeps the data.
pub(super) async fn erase_party(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<ErasedParty, UseCaseError> {
    let left: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "WITH gone AS (DELETE FROM properties.rental_parties WHERE workspace_id = $1 AND contact_id = $2 \
         RETURNING rental_id), \
         paid AS (UPDATE properties.rental_month_records SET contact_id = NULL \
         WHERE workspace_id = $1 AND contact_id = $2 RETURNING rental_id) \
         UPDATE properties.rentals SET anonymized_parties = anonymized_parties \
         + (id IN (SELECT rental_id FROM gone))::int, \
         version = version + 1, ending_reason = NULL, adjustment_index = NULL WHERE workspace_id = $1 \
         AND id IN (SELECT rental_id FROM gone UNION SELECT rental_id FROM paid) RETURNING id, property_id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let (rental_ids, property_ids): (Vec<Uuid>, Vec<Uuid>) = left.into_iter().unzip();
    let files: Vec<(Uuid, String)> = sqlx::query_as(
        "DELETE FROM properties.rental_files WHERE workspace_id = $1 AND rental_id = ANY ($2) \
         RETURNING id, storage_key",
    )
    .bind(workspace_id)
    .bind(&rental_ids)
    .fetch_all(conn)
    .await?;
    let (file_ids, storage_keys) = files.into_iter().unzip();
    Ok(ErasedParty {
        property_ids,
        file_ids,
        storage_keys,
    })
}
