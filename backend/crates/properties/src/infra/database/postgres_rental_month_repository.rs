use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::postgres_rental_repository::{
    self, RentalRow, lock_property, lock_property_of_a_mistake,
};
use super::property_row::stored;
use crate::application::repositories::traits::{
    MonthControlUpdate, MonthHistoryContent, MonthHistoryLine, MonthUpdate, RentalLedger,
    RentalMonthRepository,
};
use crate::enterprise::entities::{
    MonthAccount, MonthAmounts, MonthChange, MonthControl, MonthLedger, MonthRecords, MonthRefusal,
    MonthSheet, Receipt, Rental, RentalMonth, RentalRecord, check_control, due_on,
};
use crate::enterprise::value_objects::{
    ChargePayer, ChargedMonth, DeductionReason, MonthFeeKind, MonthRecordKind, RentReceiver,
};

pub struct PostgresRentalMonthRepository {
    pool: PgPool,
}

impl PostgresRentalMonthRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ControlRow {
    first_month: Date,
    charged_month: String,
    condominium_fee: Option<String>,
    property_tax: Option<String>,
}

impl ControlRow {
    fn read(self) -> Result<MonthControl, UseCaseError> {
        let payer = |value: Option<String>| {
            let parsed = |value: String| {
                stored(
                    "rental_controls.condominium_fee or property_tax",
                    ChargePayer::parse(&value),
                )
            };
            value.map(parsed).transpose()
        };
        Ok(MonthControl {
            first_month: RentalMonth::of(self.first_month),
            charged_month: stored(
                "rental_controls.charged_month",
                ChargedMonth::parse(&self.charged_month),
            )?,
            condominium_fee: payer(self.condominium_fee)?,
            property_tax: payer(self.property_tax)?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct MonthRow {
    month: Date,
    rent_cents: i64,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    fee_cents: i64,
    contract_rent_cents: i64,
    contract_condominium_fee_cents: Option<i64>,
    contract_property_tax_cents: Option<i64>,
    contract_fee_cents: i64,
    rent_receiver: String,
    due_on: Date,
    transfer_day: Option<i16>,
    is_dismissed: bool,
    version: i64,
}

impl MonthRow {
    fn read(self, records: MonthRecords) -> Result<MonthSheet, UseCaseError> {
        Ok(MonthSheet {
            month: RentalMonth::of(self.month),
            version: self.version,
            account: MonthAccount {
                amounts: MonthAmounts {
                    rent_cents: self.rent_cents,
                    condominium_fee_cents: self.condominium_fee_cents,
                    property_tax_cents: self.property_tax_cents,
                    fee_cents: self.fee_cents,
                },
                rent_receiver: stored(
                    "rental_months.rent_receiver",
                    RentReceiver::parse(&self.rent_receiver),
                )?,
                is_dismissed: self.is_dismissed,
                records,
            },
            due_on: self.due_on,
            transfer_day: self.transfer_day,
            seen: MonthAmounts {
                rent_cents: self.contract_rent_cents,
                condominium_fee_cents: self.contract_condominium_fee_cents,
                property_tax_cents: self.contract_property_tax_cents,
                fee_cents: self.contract_fee_cents,
            },
        })
    }
}

#[derive(sqlx::FromRow)]
struct RecordRow {
    id: Uuid,
    month: Date,
    kind: String,
    reason: Option<String>,
    happened_on: Date,
    amount_cents: i64,
    late_charges_cents: i64,
    contact_id: Option<Uuid>,
}

impl RecordRow {
    /// Deducted in one way of the money, and paid as a fee in the other.
    fn is_brokerage(&self) -> bool {
        self.reason.as_deref() == Some(DeductionReason::Brokerage.as_str())
    }

    fn add_to(&self, records: &mut MonthRecords) -> Result<(), UseCaseError> {
        let kind = MonthRecordKind::parse(&self.kind);
        match stored("rental_month_records.kind", kind)? {
            MonthRecordKind::Receipt => records.receipts.push(Receipt {
                id: self.id,
                received_on: self.happened_on,
                amount_cents: self.amount_cents,
                late_charges_cents: self.late_charges_cents,
            }),
            MonthRecordKind::Return => records.returned_cents += self.amount_cents,
            MonthRecordKind::Deduction => records.deducted_cents += self.amount_cents,
            MonthRecordKind::Transfer => {
                records.transferred_cents += self.amount_cents;
                let to = self.contact_id.map(|id| (id, self.amount_cents));
                records.transfers.extend(to);
            }
            MonthRecordKind::Fee if self.is_brokerage() => {
                records.brokerage_fee_cents += self.amount_cents;
            }
            MonthRecordKind::Fee => records.administration_fee_cents += self.amount_cents,
        }
        Ok(())
    }
}

pub(super) async fn read_ledger(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    rental_id: Uuid,
) -> Result<Option<MonthLedger>, UseCaseError> {
    let control: Option<ControlRow> = sqlx::query_as(
        "SELECT first_month, charged_month, condominium_fee, property_tax \
         FROM properties.rental_controls WHERE workspace_id = $1 AND rental_id = $2",
    )
    .bind(workspace_id)
    .bind(rental_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(control) = control else {
        return Ok(None);
    };
    let months: Vec<MonthRow> = sqlx::query_as(
        "SELECT * FROM properties.rental_months \
         WHERE workspace_id = $1 AND rental_id = $2 ORDER BY month",
    )
    .bind(workspace_id)
    .bind(rental_id)
    .fetch_all(&mut *conn)
    .await?;
    let records: Vec<RecordRow> = sqlx::query_as(
        "SELECT id, month, kind, reason, happened_on, amount_cents, late_charges_cents, contact_id \
         FROM properties.rental_month_records \
         WHERE workspace_id = $1 AND rental_id = $2 AND removed_at IS NULL ORDER BY happened_on, id",
    )
    .bind(workspace_id)
    .bind(rental_id)
    .fetch_all(conn)
    .await?;
    let sheet = |row: MonthRow| {
        let mut ours = MonthRecords::default();
        for record in records.iter().filter(|record| record.month == row.month) {
            record.add_to(&mut ours)?;
        }
        row.read(ours)
    };
    let brokerage = records.iter().filter(|record| record.is_brokerage());
    Ok(Some(MonthLedger {
        control: control.read()?,
        stored: months.into_iter().map(sheet).collect::<Result<_, _>>()?,
        brokerage_paid_cents: brokerage.map(|record| record.amount_cents).sum(),
        has_records: !records.is_empty(),
    }))
}

#[derive(sqlx::FromRow)]
struct AccountControlRow {
    rental_id: Uuid,
    #[sqlx(flatten)]
    control: ControlRow,
}

/// A month with its records already added up.
#[derive(sqlx::FromRow)]
struct AccountMonthRow {
    rental_id: Uuid,
    #[sqlx(flatten)]
    month: MonthRow,
    records_count: i64,
    receipts_count: i64,
    last_received_on: Option<Date>,
    received_cents: i64,
    late_charges_cents: i64,
    returned_cents: i64,
    deducted_cents: i64,
    transferred_cents: i64,
    administration_fee_cents: i64,
    brokerage_fee_cents: i64,
    brokerage_cents: i64,
}

impl AccountMonthRow {
    fn read(self) -> Result<MonthSheet, UseCaseError> {
        let receipt = self.last_received_on.map(|received_on| Receipt {
            id: Uuid::nil(),
            received_on,
            amount_cents: self.received_cents,
            late_charges_cents: self.late_charges_cents,
        });
        self.month.read(MonthRecords {
            receipts: receipt.into_iter().collect(),
            returned_cents: self.returned_cents,
            deducted_cents: self.deducted_cents,
            transferred_cents: self.transferred_cents,
            transfers: vec![],
            administration_fee_cents: self.administration_fee_cents,
            brokerage_fee_cents: self.brokerage_fee_cents,
        })
    }
}

/// The records are added up before they meet their months: grouping by every column of a month is slow.
const ACCOUNT_MONTHS: &str = "SELECT m.*, coalesce(r.records_count, 0) AS records_count, \
     coalesce(r.receipts_count, 0) AS receipts_count, r.last_received_on, \
     coalesce(r.received_cents, 0)::bigint AS received_cents, \
     coalesce(r.late_charges_cents, 0)::bigint AS late_charges_cents, \
     coalesce(r.returned_cents, 0)::bigint AS returned_cents, \
     coalesce(r.deducted_cents, 0)::bigint AS deducted_cents, \
     coalesce(r.transferred_cents, 0)::bigint AS transferred_cents, \
     coalesce(r.administration_fee_cents, 0)::bigint AS administration_fee_cents, \
     coalesce(r.brokerage_fee_cents, 0)::bigint AS brokerage_fee_cents, \
     coalesce(r.brokerage_cents, 0)::bigint AS brokerage_cents \
     FROM properties.rental_months m LEFT JOIN (\
     SELECT rental_id, month, count(*) AS records_count, \
     count(*) FILTER (WHERE kind = 'receipt') AS receipts_count, \
     max(happened_on) FILTER (WHERE kind = 'receipt') AS last_received_on, \
     sum(amount_cents) FILTER (WHERE kind = 'receipt') AS received_cents, \
     sum(late_charges_cents) AS late_charges_cents, \
     sum(amount_cents) FILTER (WHERE kind = 'return') AS returned_cents, \
     sum(amount_cents) FILTER (WHERE kind = 'deduction') AS deducted_cents, \
     sum(amount_cents) FILTER (WHERE kind = 'transfer') AS transferred_cents, \
     sum(amount_cents) FILTER (WHERE reason = 'administration') AS administration_fee_cents, \
     sum(amount_cents) FILTER (WHERE kind = 'fee' AND reason = 'brokerage') AS brokerage_fee_cents, \
     sum(amount_cents) FILTER (WHERE reason = 'brokerage') AS brokerage_cents \
     FROM properties.rental_month_records \
     WHERE workspace_id = $1 AND rental_id = ANY ($2) AND removed_at IS NULL \
     GROUP BY rental_id, month) r ON r.rental_id = m.rental_id AND r.month = m.month \
     WHERE m.workspace_id = $1 AND m.rental_id = ANY ($2) ORDER BY m.month";

#[derive(sqlx::FromRow)]
struct ReceiptRow {
    rental_id: Uuid,
    month: Date,
    id: Uuid,
    happened_on: Date,
    amount_cents: i64,
    late_charges_cents: i64,
}

async fn read_ledgers(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    rental_ids: &[Uuid],
) -> Result<HashMap<Uuid, MonthLedger>, UseCaseError> {
    let controls: Vec<AccountControlRow> = sqlx::query_as(
        "SELECT rental_id, first_month, charged_month, condominium_fee, property_tax \
         FROM properties.rental_controls WHERE workspace_id = $1 AND rental_id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(rental_ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut ledgers = HashMap::new();
    for row in controls {
        let ledger = MonthLedger {
            control: row.control.read()?,
            stored: vec![],
            brokerage_paid_cents: 0,
            has_records: false,
        };
        ledgers.insert(row.rental_id, ledger);
    }
    let months: Vec<AccountMonthRow> = sqlx::query_as(ACCOUNT_MONTHS)
        .bind(workspace_id)
        .bind(rental_ids)
        .fetch_all(&mut *conn)
        .await?;
    let (mut of_rentals, mut of_months): (Vec<Uuid>, Vec<Date>) = (vec![], vec![]);
    for row in months {
        let (rental_id, month) = (row.rental_id, row.month.month);
        let Some(ledger) = ledgers.get_mut(&rental_id) else {
            continue;
        };
        ledger.has_records |= row.records_count > 0;
        ledger.brokerage_paid_cents += row.brokerage_cents;
        let has_several = row.receipts_count > 1;
        let mut sheet = row.read()?;
        let has_day = sheet.transfer_day.is_some();
        if has_several && has_day && sheet.account.balance().to_transfer_cents > 0 {
            sheet.account.records.receipts.clear();
            of_rentals.push(rental_id);
            of_months.push(month);
        }
        ledger.stored.push(sheet);
    }
    let receipts: Vec<ReceiptRow> = sqlx::query_as(
        "SELECT r.rental_id, r.month, r.id, r.happened_on, r.amount_cents, r.late_charges_cents \
         FROM unnest($2::uuid[], $3::date[]) AS one (rental_id, month) \
         JOIN properties.rental_month_records r \
         ON r.workspace_id = $1 AND r.rental_id = one.rental_id AND r.month = one.month \
         WHERE r.kind = 'receipt' AND r.removed_at IS NULL ORDER BY r.happened_on, r.id",
    )
    .bind(workspace_id)
    .bind(of_rentals)
    .bind(of_months)
    .fetch_all(conn)
    .await?;
    for row in receipts {
        let month = RentalMonth::of(row.month);
        let ledger = ledgers.get_mut(&row.rental_id);
        let sheet = ledger.and_then(|ledger| {
            let mut stored = ledger.stored.iter_mut();
            stored.find(|sheet| sheet.month == month)
        });
        if let Some(sheet) = sheet {
            sheet.account.records.receipts.push(Receipt {
                id: row.id,
                received_on: row.happened_on,
                amount_cents: row.amount_cents,
                late_charges_cents: row.late_charges_cents,
            });
        }
    }
    Ok(ledgers)
}

/// The same action again, or another one that already has its id.
async fn was_done(
    conn: &mut PgConnection,
    update: &MonthUpdate<'_>,
    action_id: Uuid,
) -> Result<bool, UseCaseError> {
    let record = update.rental.record();
    let is_this_one: Option<bool> = sqlx::query_scalar(
        "SELECT rental_id = $3 AND month = $4 AND kind = $5 AND member_id = $6 FROM (\
         SELECT rental_id, month, kind, recorded_by_member_id AS member_id \
         FROM properties.rental_month_records WHERE workspace_id = $1 AND action_id = $2 \
         UNION ALL SELECT rental_id, month, kind, member_id \
         FROM properties.rental_month_events WHERE workspace_id = $1 AND action_id = $2) done",
    )
    .bind(record.workspace_id)
    .bind(action_id)
    .bind(record.id)
    .bind(update.month.first_day())
    .bind(update.change.kind())
    .bind(update.member_id)
    .fetch_optional(conn)
    .await?;
    match is_this_one {
        Some(false) => Err(no_month()),
        Some(true) => Ok(true),
        None => Ok(false),
    }
}

async fn is_removed(
    conn: &mut PgConnection,
    update: &MonthUpdate<'_>,
    id: Uuid,
) -> Result<bool, UseCaseError> {
    let record = update.rental.record();
    let is_removed: Option<bool> = sqlx::query_scalar(
        "SELECT removed_at IS NOT NULL FROM properties.rental_month_records \
         WHERE workspace_id = $1 AND rental_id = $2 AND month = $3 AND id = $4",
    )
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(update.month.first_day())
    .bind(id)
    .fetch_optional(conn)
    .await?;
    is_removed.ok_or(UseCaseError::NotFound("property rental month record"))
}

/// Who receives and the dates stay as they were when the month was first stored.
async fn save_month(
    conn: &mut PgConnection,
    record: &RentalRecord,
    sheet: &MonthSheet,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let (amounts, seen) = (&sheet.account.amounts, &sheet.seen);
    sqlx::query(
        "INSERT INTO properties.rental_months (workspace_id, rental_id, month, rent_cents, \
         condominium_fee_cents, property_tax_cents, fee_cents, contract_rent_cents, \
         contract_condominium_fee_cents, contract_property_tax_cents, contract_fee_cents, \
         rent_receiver, due_on, transfer_day, is_dismissed, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) \
         ON CONFLICT (workspace_id, rental_id, month) DO UPDATE SET \
         rent_cents = excluded.rent_cents, \
         condominium_fee_cents = excluded.condominium_fee_cents, \
         property_tax_cents = excluded.property_tax_cents, fee_cents = excluded.fee_cents, \
         contract_rent_cents = excluded.contract_rent_cents, \
         contract_condominium_fee_cents = excluded.contract_condominium_fee_cents, \
         contract_property_tax_cents = excluded.contract_property_tax_cents, \
         contract_fee_cents = excluded.contract_fee_cents, is_dismissed = excluded.is_dismissed, \
         version = rental_months.version + 1",
    )
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(sheet.month.first_day())
    .bind(amounts.rent_cents)
    .bind(amounts.condominium_fee_cents)
    .bind(amounts.property_tax_cents)
    .bind(amounts.fee_cents)
    .bind(seen.rent_cents)
    .bind(seen.condominium_fee_cents)
    .bind(seen.property_tax_cents)
    .bind(seen.fee_cents)
    .bind(sheet.account.rent_receiver.as_str())
    .bind(sheet.due_on)
    .bind(sheet.transfer_day)
    .bind(sheet.account.is_dismissed)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_record(
    conn: &mut PgConnection,
    update: &MonthUpdate<'_>,
    receipt: Receipt,
    (contact_id, reason): (Option<Uuid>, Option<&str>),
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let record = update.rental.record();
    let saved = sqlx::query(
        "INSERT INTO properties.rental_month_records (id, workspace_id, rental_id, month, \
         action_id, kind, happened_on, amount_cents, late_charges_cents, contact_id, \
         recorded_by_member_id, created_at, reason) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) \
         ON CONFLICT (workspace_id, action_id) DO NOTHING",
    )
    .bind(receipt.id)
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(update.month.first_day())
    .bind(update.action_id)
    .bind(update.change.kind())
    .bind(receipt.received_on)
    .bind(receipt.amount_cents)
    .bind(receipt.late_charges_cents)
    .bind(contact_id)
    .bind(update.member_id)
    .bind(now)
    .bind(reason)
    .execute(conn)
    .await?;
    one_saved(saved.rows_affected())
}

async fn insert_event(
    conn: &mut PgConnection,
    update: &MonthUpdate<'_>,
    amounts: Option<[MonthAmounts; 2]>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let record = update.rental.record();
    let mut insert = sqlx::query(
        "INSERT INTO properties.rental_month_events (id, workspace_id, rental_id, month, \
         action_id, kind, member_id, occurred_at, old_rent_cents, old_condominium_fee_cents, \
         old_property_tax_cents, old_fee_cents, new_rent_cents, new_condominium_fee_cents, \
         new_property_tax_cents, new_fee_cents) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) \
         ON CONFLICT (workspace_id, action_id) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(update.month.first_day())
    .bind(update.action_id)
    .bind(update.change.kind())
    .bind(update.member_id)
    .bind(now);
    for one in amounts.map_or([None; 2], |both| both.map(Some)) {
        insert = insert
            .bind(one.map(|one| one.rent_cents))
            .bind(one.and_then(|one| one.condominium_fee_cents))
            .bind(one.and_then(|one| one.property_tax_cents))
            .bind(one.map(|one| one.fee_cents));
    }
    one_saved(insert.execute(conn).await?.rows_affected())
}

/// None when the same action was saved at this instant for another property, which this one does not hold.
fn one_saved(rows: u64) -> Result<(), UseCaseError> {
    match rows {
        0 => Err(no_month()),
        _ => Ok(()),
    }
}

/// To whom it was goes at once.
async fn remove_record(
    conn: &mut PgConnection,
    update: &MonthUpdate<'_>,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE properties.rental_month_records \
         SET removed_at = $3, removed_by_member_id = $4, contact_id = NULL \
         WHERE workspace_id = $1 AND id = $2",
    )
    .bind(update.rental.record().workspace_id)
    .bind(id)
    .bind(now)
    .bind(update.member_id)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct HistoryRow {
    id: Uuid,
    kind: String,
    reason: Option<String>,
    happened_on: Option<Date>,
    amount_cents: Option<i64>,
    late_charges_cents: Option<i64>,
    contact_id: Option<Uuid>,
    is_removed: bool,
    old_rent_cents: Option<i64>,
    old_condominium_fee_cents: Option<i64>,
    old_property_tax_cents: Option<i64>,
    old_fee_cents: Option<i64>,
    new_rent_cents: Option<i64>,
    new_condominium_fee_cents: Option<i64>,
    new_property_tax_cents: Option<i64>,
    new_fee_cents: Option<i64>,
    member_id: Uuid,
    occurred_at: OffsetDateTime,
}

impl HistoryRow {
    fn read(self) -> Result<MonthHistoryLine, UseCaseError> {
        let amounts = |rent, condominium_fee_cents, property_tax_cents, fee| {
            Ok::<_, UseCaseError>(MonthAmounts {
                rent_cents: stored("rental_month_events.rent_cents", rent)?,
                condominium_fee_cents,
                property_tax_cents,
                fee_cents: stored("rental_month_events.fee_cents", fee)?,
            })
        };
        let content = match self.kind.as_str() {
            "amounts_changed" | "contract_amounts_used" => MonthHistoryContent::AmountsChanged([
                amounts(
                    self.old_rent_cents,
                    self.old_condominium_fee_cents,
                    self.old_property_tax_cents,
                    self.old_fee_cents,
                )?,
                amounts(
                    self.new_rent_cents,
                    self.new_condominium_fee_cents,
                    self.new_property_tax_cents,
                    self.new_fee_cents,
                )?,
            ]),
            "dismissed" => MonthHistoryContent::Dismissed,
            "dismissal_undone" => MonthHistoryContent::DismissalUndone,
            kind => {
                let kind = stored("rental_month_records.kind", MonthRecordKind::parse(kind))?;
                let reason = self.reason.as_deref();
                let reason_of = |of| reason.filter(|_| kind == of);
                MonthHistoryContent::Record {
                    kind,
                    happened_on: stored("rental_month_records.happened_on", self.happened_on)?,
                    amount_cents: self.amount_cents.unwrap_or_default(),
                    late_charges_cents: self.late_charges_cents.unwrap_or_default(),
                    contact_id: self.contact_id,
                    reason: reason_of(MonthRecordKind::Deduction).and_then(DeductionReason::parse),
                    fee_kind: reason_of(MonthRecordKind::Fee).and_then(MonthFeeKind::parse),
                    is_removed: self.is_removed,
                }
            }
        };
        Ok(MonthHistoryLine {
            id: self.id,
            content,
            member_id: self.member_id,
            occurred_at: self.occurred_at,
        })
    }
}

/// Only while nothing is recorded, so nothing that was paid has another due date. The amounts stay.
async fn move_due_dates(
    conn: &mut PgConnection,
    update: &MonthControlUpdate<'_>,
    stored: &[MonthSheet],
) -> Result<(), UseCaseError> {
    let record = update.rental.record();
    let charged = update.control.charged_month;
    let (months, dates): (Vec<_>, Vec<_>) = stored
        .iter()
        .map(|sheet| {
            let date = due_on(&record.terms, charged, sheet.month);
            (sheet.month.first_day(), date)
        })
        .unzip();
    sqlx::query(
        "UPDATE properties.rental_months m SET due_on = moved.due_on, version = m.version + 1 \
         FROM unnest($3::date[], $4::date[]) AS moved (month, due_on) \
         WHERE m.workspace_id = $1 AND m.rental_id = $2 AND m.month = moved.month",
    )
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(months)
    .bind(dates)
    .execute(conn)
    .await?;
    Ok(())
}

fn no_month() -> UseCaseError {
    UseCaseError::NotFound("property rental month")
}

#[async_trait]
impl RentalMonthRepository for PostgresRentalMonthRepository {
    async fn find_ledger(
        &self,
        workspace_id: Uuid,
        rental_id: Uuid,
    ) -> Result<Option<MonthLedger>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        read_ledger(&mut conn, workspace_id, rental_id).await
    }

    async fn list_ledgers(&self, workspace_id: Uuid) -> Result<Vec<RentalLedger>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let sql = postgres_rental_repository::select(
            "p.deleted_at IS NULL AND p.anonymized_at IS NULL AND r.anonymized_parties = 0 \
             AND EXISTS (SELECT 1 FROM properties.rental_controls control \
             WHERE control.workspace_id = r.workspace_id AND control.rental_id = r.id)",
        );
        let rows: Vec<RentalRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .fetch_all(&mut *conn)
            .await?;
        let rentals = postgres_rental_repository::read(&mut conn, workspace_id, rows).await?;
        let ids: Vec<Uuid> = rentals.iter().map(|(_, one)| one.record().id).collect();
        let mut ledgers = read_ledgers(&mut conn, workspace_id, &ids).await?;
        let with_months = |(property, rental): (_, Rental)| {
            let ledger = ledgers.remove(&rental.record().id)?;
            Some(RentalLedger {
                property,
                rental,
                ledger,
            })
        };
        Ok(rentals.into_iter().filter_map(with_months).collect())
    }

    async fn save_control(
        &self,
        update: MonthControlUpdate<'_>,
    ) -> Result<Option<MonthRefusal>, UseCaseError> {
        let (record, control) = (update.rental.record(), &update.control);
        let mut tx = self.pool.begin().await?;
        lock_property(&mut tx, record.workspace_id, record.property_id).await?;
        // Every change of the contract and of its people moves it, so the rental of the page is the one of now.
        let moved = sqlx::query(
            "UPDATE properties.rentals SET version = version + 1 \
             WHERE workspace_id = $1 AND id = $2 AND version = $3",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(record.version)
        .execute(&mut *tx)
        .await?;
        if moved.rows_affected() == 0 {
            return Ok(Some(MonthRefusal::MonthChanged));
        }
        let before = read_ledger(&mut tx, record.workspace_id, record.id).await?;
        let now = clock::now();
        let today = clock::business_date(now);
        if let Some(refusal) = check_control(update.rental, before.as_ref(), control, today)? {
            return Ok(Some(refusal));
        }
        sqlx::query(
            "INSERT INTO properties.rental_controls (workspace_id, rental_id, first_month, \
             charged_month, condominium_fee, property_tax, turned_on_by_member_id, created_at, \
             updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8) \
             ON CONFLICT (workspace_id, rental_id) DO UPDATE SET first_month = excluded.first_month, \
             charged_month = excluded.charged_month, condominium_fee = excluded.condominium_fee, \
             property_tax = excluded.property_tax, updated_at = excluded.updated_at",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(control.first_month.first_day())
        .bind(control.charged_month.as_str())
        .bind(control.condominium_fee.map(ChargePayer::as_str))
        .bind(control.property_tax.map(ChargePayer::as_str))
        .bind(update.member_id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if let Some(before) = &before
            && before.control.charged_month != control.charged_month
        {
            move_due_dates(&mut tx, &update, &before.stored).await?;
        }
        outbox::publish(&mut tx, &update.audit).await?;
        tx.commit().await?;
        Ok(None)
    }

    async fn change_month(
        &self,
        update: MonthUpdate<'_>,
    ) -> Result<Option<MonthRefusal>, UseCaseError> {
        let record = update.rental.record();
        let mut tx = self.pool.begin().await?;
        // An erasure closes the rental to everything but this: a payment recorded by mistake holds it.
        let is_removal = matches!(update.change, MonthChange::Removal(_));
        // Whatever changes the contract, its people or another month of it waits here too.
        match is_removal {
            true => {
                lock_property_of_a_mistake(&mut tx, record.workspace_id, record.property_id)
                    .await?;
            }
            false => lock_property(&mut tx, record.workspace_id, record.property_id).await?,
        }
        if let Some(action_id) = update.action_id
            && was_done(&mut tx, &update, action_id).await?
        {
            return Ok(None);
        }
        if let MonthChange::Removal(id) = update.change
            && is_removed(&mut tx, &update, id).await?
        {
            return Ok(None);
        }
        let now_stored: Option<(i64, i16)> = sqlx::query_as(
            "SELECT version, anonymized_parties FROM properties.rentals \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .fetch_optional(&mut *tx)
        .await?;
        let (version, anonymized_parties) =
            now_stored.ok_or(UseCaseError::NotFound("property rental"))?;
        let ledger = read_ledger(&mut tx, record.workspace_id, record.id).await?;
        let ledger = ledger.ok_or_else(|| {
            UseCaseError::Refused("Ligue antes o controle mês a mês desta locação.".into())
        })?;
        let mut kept = ledger.stored.iter();
        if update
            .change
            .is_done(kept.find(|sheet| sheet.month == update.month))
        {
            return Ok(None);
        }
        if anonymized_parties > 0 && !is_removal {
            return Ok(Some(MonthRefusal::PersonErased));
        }
        // Recording does not move the version of the rental, so it is only compared.
        if version != record.version || version != update.rental_version {
            return Ok(Some(MonthRefusal::MonthChanged));
        }
        let now = clock::now();
        let today = clock::business_date(now);
        let sheets = ledger.sheets(update.rental, today);
        let mut sheet = sheets
            .into_iter()
            .find(|sheet| sheet.month == update.month)
            .ok_or_else(no_month)?;
        if sheet.version != update.month_version {
            return Ok(Some(MonthRefusal::MonthChanged));
        }
        let before = sheet.account.amounts;
        let contract = (update.rental, &ledger);
        if let Some(refusal) = sheet.change(&update.change, contract, today)? {
            return Ok(Some(refusal));
        }
        save_month(&mut tx, record, &sheet, now).await?;
        let without_charges = |received_on, amount_cents| Receipt {
            id: Uuid::now_v7(),
            received_on,
            amount_cents,
            late_charges_cents: 0,
        };
        match update.change {
            MonthChange::Receipt(receipt) => {
                insert_record(&mut tx, &update, receipt, (None, None), now).await?;
            }
            MonthChange::Return {
                returned_on,
                amount_cents,
            } => {
                let record = without_charges(returned_on, amount_cents);
                insert_record(&mut tx, &update, record, (None, None), now).await?;
            }
            MonthChange::Transfer {
                transferred_on,
                amount_cents,
                contact_id,
                ..
            } => {
                let record = without_charges(transferred_on, amount_cents);
                insert_record(&mut tx, &update, record, (Some(contact_id), None), now).await?;
            }
            MonthChange::Deduction {
                deducted_on,
                amount_cents,
                reason,
                ..
            } => {
                let record = without_charges(deducted_on, amount_cents);
                let reason = (None, Some(reason.as_str()));
                insert_record(&mut tx, &update, record, reason, now).await?;
            }
            MonthChange::Fee {
                received_on,
                amount_cents,
                kind,
            } => {
                let record = without_charges(received_on, amount_cents);
                let reason = (None, Some(kind.as_str()));
                insert_record(&mut tx, &update, record, reason, now).await?;
            }
            MonthChange::Removal(id) => remove_record(&mut tx, &update, id, now).await?,
            MonthChange::Amounts { amounts, .. } | MonthChange::ContractAmounts(amounts) => {
                insert_event(&mut tx, &update, Some([before, amounts]), now).await?;
            }
            MonthChange::Dismissal | MonthChange::DismissalUndone => {
                insert_event(&mut tx, &update, None, now).await?;
            }
        }
        outbox::publish(&mut tx, &update.audit).await?;
        tx.commit().await?;
        Ok(None)
    }

    async fn list_changes(
        &self,
        workspace_id: Uuid,
        rental_id: Uuid,
        month: RentalMonth,
        page: PageRequest,
    ) -> Result<(Vec<MonthHistoryLine>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM properties.rental_month_records \
             WHERE workspace_id = $1 AND rental_id = $2 AND month = $3) \
             + (SELECT count(*) FROM properties.rental_month_events \
             WHERE workspace_id = $1 AND rental_id = $2 AND month = $3)",
        )
        .bind(workspace_id)
        .bind(rental_id)
        .bind(month.first_day())
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<HistoryRow> = sqlx::query_as(
            "SELECT id, kind, reason, happened_on, amount_cents, late_charges_cents, contact_id, \
             removed_at IS NOT NULL AS is_removed, NULL::bigint AS old_rent_cents, \
             NULL::bigint AS old_condominium_fee_cents, NULL::bigint AS old_property_tax_cents, \
             NULL::bigint AS old_fee_cents, NULL::bigint AS new_rent_cents, \
             NULL::bigint AS new_condominium_fee_cents, NULL::bigint AS new_property_tax_cents, \
             NULL::bigint AS new_fee_cents, recorded_by_member_id AS member_id, \
             created_at AS occurred_at FROM properties.rental_month_records \
             WHERE workspace_id = $1 AND rental_id = $2 AND month = $3 \
             UNION ALL SELECT id, kind, NULL, NULL, NULL, NULL, NULL, false, old_rent_cents, \
             old_condominium_fee_cents, old_property_tax_cents, old_fee_cents, new_rent_cents, \
             new_condominium_fee_cents, new_property_tax_cents, new_fee_cents, member_id, \
             occurred_at FROM properties.rental_month_events \
             WHERE workspace_id = $1 AND rental_id = $2 AND month = $3 \
             ORDER BY occurred_at DESC, id DESC LIMIT $4 OFFSET $5",
        )
        .bind(workspace_id)
        .bind(rental_id)
        .bind(month.first_day())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let lines = rows.into_iter().map(HistoryRow::read);
        Ok((lines.collect::<Result<_, _>>()?, total.unsigned_abs()))
    }
}
