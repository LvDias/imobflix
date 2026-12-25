use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::postgres_rental_repository::lock_property;
use super::property_row::stored;
use crate::application::repositories::traits::{MonthControlUpdate, RentalMonthRepository};
use crate::enterprise::entities::{
    MonthAccount, MonthAmounts, MonthControl, MonthLedger, MonthRecords, MonthRefusal, MonthSheet,
    Receipt, RentalMonth, check_control, due_on,
};
use crate::enterprise::value_objects::{
    ChargePayer, ChargedMonth, DeductionReason, MonthRecordKind, RentReceiver,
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
            MonthRecordKind::Fee if self.is_brokerage() => {}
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
        "SELECT month, kind, reason, happened_on, amount_cents, late_charges_cents, contact_id \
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
}
