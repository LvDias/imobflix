use std::collections::BTreeMap;

use serde_json::json;
use shared_kernel::{OutboxEvent, RENTAL_FEE_CHANGED, RENTAL_FEE_RECORDED, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::property_row::stored;
use crate::application::repositories::traits::MonthUpdate;
use crate::enterprise::entities::{
    MonthAccount, MonthAmounts, MonthChange, MonthRecords, property_code,
};
use crate::enterprise::value_objects::{DeductionReason, MonthRecordKind, RentReceiver};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RentalFeeKind {
    Administration,
    Brokerage,
}

/// What the broker earned with one record of a month. There is no field for the rent, a charge, the late charges
/// or a transfer, so the finance never sees them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RentalFee {
    pub record_id: Uuid,
    pub kind: RentalFeeKind,
    pub property_code: String,
    /// The first day of the month of use.
    pub month: Date,
    pub happened_on: Date,
    /// Zero when the record was removed or earned nothing.
    pub amount_cents: i64,
}

#[derive(sqlx::FromRow)]
struct FeeRow {
    is_asked: bool,
    id: Uuid,
    rental_id: Uuid,
    month: Date,
    kind: String,
    reason: Option<String>,
    happened_on: Date,
    amount_cents: i64,
    is_removed: bool,
    rent_cents: i64,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    fee_cents: i64,
    rent_receiver: String,
    is_dismissed: bool,
    code_number: i32,
}

/// The records among `record_ids` that may earn something for the broker. The others, and the ones that do not exist
/// any more, are left out. Whoever asks checks who may see them.
pub async fn rental_fees(
    pool: &PgPool,
    workspace_id: Uuid,
    record_ids: &[Uuid],
) -> Result<Vec<RentalFee>, UseCaseError> {
    // One statement, so that a month never comes with the amounts of one instant and the receipts of another.
    let rows: Vec<FeeRow> = sqlx::query_as(
        "SELECT r.id = ANY ($2) AS is_asked, r.id, r.rental_id, r.month, r.kind, r.reason, r.happened_on, \
         r.amount_cents, r.removed_at IS NOT NULL AS is_removed, m.rent_cents, m.condominium_fee_cents, \
         m.property_tax_cents, m.fee_cents, m.rent_receiver, m.is_dismissed, p.code_number \
         FROM properties.rental_month_records r \
         JOIN properties.rental_months m ON m.workspace_id = r.workspace_id \
         AND m.rental_id = r.rental_id AND m.month = r.month \
         JOIN properties.rentals l ON l.workspace_id = r.workspace_id AND l.id = r.rental_id \
         JOIN properties.properties p ON p.workspace_id = r.workspace_id AND p.id = l.property_id \
         WHERE r.workspace_id = $1 AND (r.rental_id, r.month) IN (SELECT asked.rental_id, asked.month \
         FROM properties.rental_month_records asked WHERE asked.workspace_id = $1 AND asked.id = ANY ($2)) \
         ORDER BY r.created_at, r.id",
    )
    .bind(workspace_id)
    .bind(record_ids)
    .fetch_all(pool)
    .await?;
    let mut months: BTreeMap<(Uuid, Date), Vec<FeeRow>> = BTreeMap::new();
    for row in rows {
        months
            .entry((row.rental_id, row.month))
            .or_default()
            .push(row);
    }
    let mut fees = Vec::new();
    for rows in months.values() {
        read_month(rows, &mut fees)?;
    }
    Ok(fees)
}

fn read_month(rows: &[FeeRow], fees: &mut Vec<RentalFee>) -> Result<(), UseCaseError> {
    let Some(first) = rows.first() else {
        return Ok(());
    };
    let receiver = RentReceiver::parse(&first.rent_receiver);
    let receiver = stored("rental_months.rent_receiver", receiver)?;
    let account = MonthAccount {
        amounts: MonthAmounts {
            rent_cents: first.rent_cents,
            condominium_fee_cents: first.condominium_fee_cents,
            property_tax_cents: first.property_tax_cents,
            fee_cents: first.fee_cents,
        },
        rent_receiver: receiver,
        is_dismissed: first.is_dismissed,
        records: MonthRecords::default(),
    };
    let mut read = Vec::new();
    for row in rows {
        let kind = MonthRecordKind::parse(&row.kind);
        read.push((row, stored("rental_month_records.kind", kind)?));
    }
    let movements: Vec<(Option<Uuid>, i64)> = read
        .iter()
        .filter(|(row, _)| !row.is_removed)
        .filter_map(|(row, kind)| match kind {
            MonthRecordKind::Receipt => Some((Some(row.id), row.amount_cents)),
            MonthRecordKind::Return => Some((None, row.amount_cents)),
            _ => None,
        })
        .collect();
    let of_receipts = account.fee_of_receipts(&movements);
    for (row, kind) in read {
        let is_brokerage = row.reason.as_deref() == Some(DeductionReason::Brokerage.as_str());
        let earned = match kind {
            // Straight to the landlord, the broker earns when the fee is paid, which is a record of its own.
            MonthRecordKind::Receipt if receiver == RentReceiver::Broker => {
                let mut found = of_receipts.iter().filter(|(id, _)| *id == row.id);
                found.next().map_or(0, |(_, cents)| *cents)
            }
            MonthRecordKind::Fee => row.amount_cents,
            MonthRecordKind::Deduction if is_brokerage => row.amount_cents,
            _ => continue,
        };
        if row.is_asked {
            fees.push(RentalFee {
                record_id: row.id,
                kind: match is_brokerage {
                    true => RentalFeeKind::Brokerage,
                    false => RentalFeeKind::Administration,
                },
                property_code: property_code(row.code_number),
                month: row.month,
                happened_on: row.happened_on,
                amount_cents: if row.is_removed { 0 } else { earned },
            });
        }
    }
    Ok(())
}

/// Tells the finance which records to look at again, only by their ids.
pub(super) async fn publish(
    conn: &mut PgConnection,
    update: &MonthUpdate<'_>,
) -> Result<(), UseCaseError> {
    let removed = match update.change {
        // Never moves what the other records of the month are worth.
        MonthChange::Return { .. } | MonthChange::Transfer { .. } => return Ok(()),
        MonthChange::Receipt(_) | MonthChange::Deduction { .. } | MonthChange::Fee { .. } => {
            return match update.sends_fees {
                true => publish_new(conn, update).await,
                false => Ok(()),
            };
        }
        MonthChange::Removal(id) => Some(id),
        MonthChange::Amounts { .. }
        | MonthChange::ContractAmounts(_)
        | MonthChange::Dismissal
        | MonthChange::DismissalUndone => None,
    };
    let record = update.rental.record();
    // Also with the switch off: the finance only looks at the reviews that it already has.
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT r.id FROM properties.rental_month_records r \
         JOIN properties.rental_months m ON m.workspace_id = r.workspace_id \
         AND m.rental_id = r.rental_id AND m.month = r.month \
         WHERE r.workspace_id = $1 AND r.rental_id = $2 AND r.month = $3 \
         AND (r.removed_at IS NULL OR r.id = $4) \
         AND ((r.kind = 'receipt' AND m.rent_receiver = 'broker') OR r.kind = 'fee' \
         OR r.reason = 'brokerage') ORDER BY r.created_at, r.id",
    )
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(update.month.first_day())
    .bind(removed)
    .fetch_all(&mut *conn)
    .await?;
    send(conn, update, RENTAL_FEE_CHANGED, &ids).await
}

async fn publish_new(
    conn: &mut PgConnection,
    update: &MonthUpdate<'_>,
) -> Result<(), UseCaseError> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT r.id FROM properties.rental_month_records r \
         JOIN properties.rental_months m ON m.workspace_id = r.workspace_id \
         AND m.rental_id = r.rental_id AND m.month = r.month \
         WHERE r.workspace_id = $1 AND r.action_id = $2 \
         AND ((r.kind = 'receipt' AND m.rent_receiver = 'broker') OR r.kind = 'fee' \
         OR r.reason = 'brokerage')",
    )
    .bind(update.rental.record().workspace_id)
    .bind(update.action_id)
    .fetch_all(&mut *conn)
    .await?;
    send(conn, update, RENTAL_FEE_RECORDED, &ids).await
}

async fn send(
    conn: &mut PgConnection,
    update: &MonthUpdate<'_>,
    event_type: &str,
    record_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    let record = update.rental.record();
    let events: Vec<OutboxEvent> = record_ids
        .iter()
        .map(|id| {
            let payload = json!({
                "record_id": id,
                "rental_id": record.id,
                "property_id": record.property_id,
            });
            OutboxEvent::new(record.workspace_id, event_type, payload)
        })
        .collect();
    outbox::publish_all(conn, &events).await
}
