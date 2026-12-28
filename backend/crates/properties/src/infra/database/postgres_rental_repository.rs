use std::sync::Arc;

use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{AuditAction, AuditChanges, PageRequest, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::captor_notice::{Told, tell_captor};
use super::owner_lock::{HeldCustomer, OwnerLock, has_all, refuse_brought_by_another};
use super::postgres_property_repository::insert_event;
use super::property_row::stored;
use super::seen_by::{bind_seen, seen as seen_by};
use super::write_door::{WriteDoor, lock_in_agency};
use crate::application::audit::rental_event;
use crate::application::repositories::traits::{
    AdjustmentChange, PropertyMove, RentalChange, RentalEvent, RentalRepository, RentalUpdate,
    RentedProperty,
};
use crate::application::scope::{SeenBy, Writer};
use crate::application::usecases::rental::list_of;
use crate::enterprise::entities::{
    Adjustment, Ending, Management, MonthControl, NOT_THE_OWNER, Rental, RentalFee, RentalRecord,
    RentalTerms, property_code,
};
use crate::enterprise::value_objects::{
    ChargePayer, HistoryKind, RentReceiver, RentalEventKind, RentalFeeBase, RentalField,
    RentalGuarantee, RentalKind, RentalRole,
};

const IN_FORCE: &str = "Este imóvel já tem uma locação em vigor. Encerre antes de registrar outra.";

const NOT_THERE: &str =
    "Uma pessoa desta locação não está mais cadastrada. O encerramento não pode ser desfeito.";
const GONE: &str = "Um destes clientes não está mais cadastrado. Confira as pessoas da locação.";
/// One text for every reason: the person does not see who it is about.
const NOT_NOW: &str =
    "Este proprietário não pode entrar na locação agora. Fale com o titular ou um administrador.";
const ASKED_TO_BE_ERASED: &str = "Há um pedido aberto para apagar os dados deste cliente. Só o titular ou um administrador que não trouxe o cliente pode colocar esta pessoa na locação.";
const RETAINED: &str =
    "Este cliente está em um negócio retido e não pode entrar em uma locação agora.";
const OF_ANOTHER: &str = "Este cliente não foi trazido pelo corretor deste imóvel. A locação de um imóvel de corretor só aceita clientes que ele trouxe.";
const NOT_AN_OWNER: &str =
    "Esta pessoa não é mais proprietária deste imóvel. Confira os locadores.";

pub struct PostgresRentalRepository {
    pool: PgPool,
    door: WriteDoor,
    owner_lock: Arc<dyn OwnerLock>,
}

impl PostgresRentalRepository {
    pub fn new(door: impl Into<WriteDoor>, owner_lock: Arc<dyn OwnerLock>) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
            owner_lock,
        }
    }

    /// After the door, the customers first, then the property, and only then the rental (ADR 0004).
    async fn hold(
        &self,
        conn: &mut PgConnection,
        update: &RentalUpdate<'_>,
    ) -> Result<(), UseCaseError> {
        let record = update.rental.record();
        let (writer, entering) = (update.writer, update.entering);
        // Who comes back with the ending was already in the rental.
        let is_undoing_ending = is_undoing_ending(update);
        let held = match is_undoing_ending {
            true => self.owner_lock.hold(conn, writer.actor, entering).await?,
            false => {
                let held = self
                    .owner_lock
                    .hold_for_rental(conn, writer.actor, entering);
                held.await?
            }
        };
        if !has_all(&held, &entering.ids()) {
            return Err(match has_all(&held, &entering.seen) {
                _ if is_undoing_ending => UseCaseError::Refused(NOT_THERE.into()),
                true => UseCaseError::Refused(NOT_NOW.into()),
                false => UseCaseError::validation("tenant_ids", GONE),
            });
        }
        let lists = RentalRole::ALL.iter().map(|role| {
            let parties = record.terms.parties().filter(|(theirs, _)| theirs == role);
            let ids: Vec<Uuid> = parties.map(|(_, id)| id).collect();
            (list_of(*role), ids)
        });
        let lists: Vec<_> = lists.collect();
        for (field, ids) in &lists {
            let has = |is: fn(&HeldCustomer) -> bool| {
                held.iter().any(|one| is(one) && ids.contains(&one.id))
            };
            if has(|one| one.is_retained) {
                return Err(UseCaseError::validation(field, RETAINED));
            }
            if has(|one| one.is_asked_to_be_erased) {
                return Err(UseCaseError::validation(field, ASKED_TO_BE_ERASED));
            }
        }
        lock_in_agency(conn, writer, record.property_id).await?;
        lock_property(conn, record.workspace_id, record.property_id).await?;
        if !is_undoing_ending {
            for (field, ids) in &lists {
                refuse_brought_by_another(writer, &held, (field, ids), OF_ANOTHER)?;
            }
        }
        Ok(())
    }
}

fn is_undoing_ending(update: &RentalUpdate<'_>) -> bool {
    let event = update.event.as_ref();
    event.is_some_and(|event| event.kind == RentalEventKind::EndingUndone)
}

/// The months do not go with the rental by themselves, so that no payment is erased in silence.
async fn erase_months(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    rental_id: Uuid,
) -> Result<(), UseCaseError> {
    let has_records: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.rental_month_records \
         WHERE workspace_id = $1 AND rental_id = $2 AND removed_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(rental_id)
    .fetch_one(&mut *conn)
    .await?;
    if has_records {
        return Err(UseCaseError::Refused(
            "Esta locação tem pagamentos registrados. Remova os registros antes.".into(),
        ));
    }
    for erase in [
        "DELETE FROM properties.rental_month_events WHERE workspace_id = $1 AND rental_id = $2",
        "DELETE FROM properties.rental_month_records \
         WHERE workspace_id = $1 AND rental_id = $2 AND removed_at IS NOT NULL",
        "DELETE FROM properties.rental_months WHERE workspace_id = $1 AND rental_id = $2",
    ] {
        let erase = sqlx::query(erase).bind(workspace_id).bind(rental_id);
        erase.execute(&mut *conn).await?;
    }
    Ok(())
}

/// Every write of a rental waits here, and so does everything that needs to know whether one is in
/// force.
pub(super) async fn lock_property(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    let is_closed: Option<bool> = sqlx::query_scalar(
        "SELECT deleted_at IS NOT NULL OR anonymized_at IS NOT NULL FROM properties.properties \
         WHERE workspace_id = $1 AND id = $2 AND leaving_since IS NULL FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(property_id)
    .fetch_optional(conn)
    .await?;
    match is_closed {
        None => Err(UseCaseError::NotFound("property")),
        Some(true) => Err(UseCaseError::Refused(
            "Este imóvel foi removido ou ficou sem os dados do proprietário, e a locação dele não muda mais."
                .into(),
        )),
        Some(false) => Ok(()),
    }
}

/// What was recorded by mistake leaves also a property that lost the data of its owner.
pub(super) async fn lock_property_of_a_mistake(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    let held: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM properties.properties \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL \
         AND leaving_since IS NULL FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(property_id)
    .fetch_optional(conn)
    .await?;
    held.map(|_| ()).ok_or(UseCaseError::NotFound("property"))
}

/// The caller holds the property.
pub async fn has_rental_in_force(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.rentals \
         WHERE workspace_id = $1 AND property_id = $2 AND ended_on IS NULL)",
    )
    .bind(workspace_id)
    .bind(property_id)
    .fetch_one(conn)
    .await?)
}

/// Whether any of them is a landlord of the rental in force. The caller holds the property.
pub async fn has_landlord_in_force(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
    contact_ids: &[Uuid],
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.rentals r JOIN properties.rental_parties party \
         ON party.workspace_id = r.workspace_id AND party.rental_id = r.id \
         WHERE r.workspace_id = $1 AND r.property_id = $2 AND r.ended_on IS NULL \
         AND party.role = 'landlord' AND party.contact_id = ANY ($3))",
    )
    .bind(workspace_id)
    .bind(property_id)
    .bind(contact_ids)
    .fetch_one(conn)
    .await?)
}

async fn move_property(
    conn: &mut PgConnection,
    change: &PropertyMove,
    member_id: Uuid,
) -> Result<(), UseCaseError> {
    let (before, after) = (change.before.record(), change.after.record());
    let written = sqlx::query(
        "UPDATE properties.properties SET version = $4, status = $5, updated_at = now() \
         WHERE workspace_id = $1 AND id = $2 AND version = $3",
    )
    .bind(after.workspace_id)
    .bind(after.id)
    .bind(before.version)
    .bind(after.version)
    .bind(after.status.as_str())
    .execute(&mut *conn)
    .await?;
    if written.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("property".into()));
    }
    if before.status != after.status {
        let statuses = Some([before.status, after.status]);
        let kind = HistoryKind::StatusChanged;
        insert_event(&mut *conn, kind, statuses, &[], after, Some(member_id)).await?;
    }
    match &change.audit {
        Some(audit) => outbox::publish(conn, audit).await,
        None => Ok(()),
    }
}

async fn check_landlords(
    conn: &mut PgConnection,
    update: &RentalUpdate<'_>,
) -> Result<(), UseCaseError> {
    let record = update.rental.record();
    let owners: Vec<Uuid> = sqlx::query_scalar(
        "SELECT contact_id FROM properties.owners WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(record.workspace_id)
    .bind(record.property_id)
    .fetch_all(conn)
    .await?;
    if update.added_landlords.iter().all(|id| owners.contains(id)) {
        return Ok(());
    }
    let referred = &update.entering.referred;
    match is_undoing_ending(update) {
        true => Err(UseCaseError::Refused(NOT_THE_OWNER.into())),
        // They were an owner when the page gave their reference.
        false if !referred.iter().all(|id| owners.contains(id)) => {
            Err(UseCaseError::Refused(NOT_AN_OWNER.into()))
        }
        false => Err(UseCaseError::validation(
            "landlord_ids",
            "Escolha entre os proprietários deste imóvel.",
        )),
    }
}

/// `$1` is the account.
pub(super) fn select(more: &str) -> String {
    let of = |role: &str| {
        format!(
            "ARRAY(SELECT party.contact_id FROM properties.rental_parties party \
             WHERE party.workspace_id = r.workspace_id AND party.rental_id = r.id \
             AND party.role = '{role}' ORDER BY party.contact_id) AS {role}_ids"
        )
    };
    format!(
        "SELECT r.*, {}, {}, {}, \
         (SELECT CASE WHEN count(party.share) = count(*) AND sum(party.share) = 100 \
         THEN array_agg(party.share ORDER BY party.contact_id) END FROM properties.rental_parties party \
         WHERE party.workspace_id = r.workspace_id AND party.rental_id = r.id AND party.role = 'landlord') \
         AS landlord_shares, p.code_number, p.title, p.deleted_at IS NOT NULL AS is_property_removed, \
         NOT EXISTS (SELECT 1 FROM properties.rentals later WHERE later.workspace_id = r.workspace_id \
         AND later.property_id = r.property_id AND later.created_at > r.created_at) AS is_last, \
         NOT EXISTS (SELECT 1 FROM properties.rental_parties party WHERE party.workspace_id = r.workspace_id \
         AND party.rental_id = r.id AND party.role = 'landlord' AND NOT EXISTS (SELECT 1 \
         FROM properties.owners o WHERE o.workspace_id = r.workspace_id AND o.property_id = r.property_id \
         AND o.contact_id = party.contact_id)) AS is_of_the_owners \
         FROM properties.rentals r JOIN properties.properties p \
         ON p.workspace_id = r.workspace_id AND p.id = r.property_id \
         WHERE r.workspace_id = $1 AND p.transferred_at IS NULL AND {more}",
        of("landlord"),
        of("tenant"),
        of("guarantor")
    )
}

#[derive(sqlx::FromRow)]
pub(super) struct RentalRow {
    id: Uuid,
    workspace_id: Uuid,
    property_id: Uuid,
    action_id: Uuid,
    kind: String,
    starts_on: Date,
    term_started_on: Date,
    ends_on: Option<Date>,
    rent_cents: i64,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    due_day: i16,
    guarantee: Option<String>,
    guarantee_ends_on: Option<Date>,
    adjustment_index: Option<String>,
    next_adjustment_on: Option<Date>,
    rent_receiver: Option<String>,
    fee_cents: Option<i64>,
    fee_percentage: Option<Decimal>,
    fee_base: Option<String>,
    transfer_day: Option<i16>,
    brokerage_cents: Option<i64>,
    ended_on: Option<Date>,
    ending_reason: Option<String>,
    agreed_penalty_cents: Option<i64>,
    penalty_cents: Option<i64>,
    is_renewal_dismissed: bool,
    anonymized_parties: i16,
    registered_by_member_id: Uuid,
    version: i64,
    created_at: OffsetDateTime,
    shares_set_at: Option<OffsetDateTime>,
    landlord_ids: Vec<Uuid>,
    landlord_shares: Option<Vec<Decimal>>,
    tenant_ids: Vec<Uuid>,
    guarantor_ids: Vec<Uuid>,
    code_number: i32,
    title: String,
    is_property_removed: bool,
    is_last: bool,
    is_of_the_owners: bool,
}

impl RentalRow {
    fn management(&self) -> Result<Option<Management>, UseCaseError> {
        let Some(receiver) = &self.rent_receiver else {
            return Ok(None);
        };
        let fee = match (self.fee_cents, self.fee_percentage, &self.fee_base) {
            (Some(cents), _, _) => Some(RentalFee::Amount(cents)),
            (None, Some(percentage), Some(base)) => Some(RentalFee::Percentage(
                percentage.normalize(),
                stored("rentals.fee_base", RentalFeeBase::parse(base))?,
            )),
            _ => None,
        };
        Ok(Some(Management {
            rent_receiver: stored("rentals.rent_receiver", RentReceiver::parse(receiver))?,
            fee,
            transfer_day: self.transfer_day,
        }))
    }

    fn read(self, adjustments: Vec<Adjustment>) -> Result<(RentedProperty, Rental), UseCaseError> {
        let management = self.management()?;
        let guarantee = |value: &String| {
            let guarantee = RentalGuarantee::parse(value);
            stored("rentals.guarantee", guarantee)
        };
        let rental = Rental::restore(RentalRecord {
            id: self.id,
            workspace_id: self.workspace_id,
            property_id: self.property_id,
            action_id: self.action_id,
            terms: RentalTerms {
                kind: stored("rentals.kind", RentalKind::parse(&self.kind))?,
                landlord_ids: self.landlord_ids,
                tenant_ids: self.tenant_ids,
                guarantor_ids: self.guarantor_ids,
                starts_on: self.starts_on,
                ends_on: self.ends_on,
                rent_cents: self.rent_cents,
                condominium_fee_cents: self.condominium_fee_cents,
                property_tax_cents: self.property_tax_cents,
                due_day: self.due_day,
                guarantee: self.guarantee.as_ref().map(guarantee).transpose()?,
                guarantee_ends_on: self.guarantee_ends_on,
                adjustment_index: self.adjustment_index,
                next_adjustment_on: self.next_adjustment_on,
                management,
                brokerage_cents: self.brokerage_cents,
                landlord_shares: self.landlord_shares,
            },
            term_started_on: self.term_started_on,
            adjustments,
            ending: self.ended_on.map(|ended_on| Ending {
                ended_on,
                reason: self.ending_reason,
                penalty: self
                    .agreed_penalty_cents
                    .zip(self.penalty_cents)
                    .map(|(agreed, in_proportion)| [agreed, in_proportion]),
            }),
            is_renewal_dismissed: self.is_renewal_dismissed,
            is_last: self.is_last,
            is_of_the_owners: self.is_of_the_owners,
            anonymized_parties: self.anonymized_parties,
            registered_by_member_id: self.registered_by_member_id,
            version: self.version,
            created_at: self.created_at,
            shares_set_at: self.shares_set_at,
        });
        let property = RentedProperty {
            id: self.property_id,
            code: property_code(self.code_number),
            title: self.title,
            is_removed: self.is_property_removed,
        };
        Ok((property, rental))
    }
}

#[derive(sqlx::FromRow)]
struct AdjustmentRow {
    rental_id: Uuid,
    id: Uuid,
    old_rent_cents: i64,
    new_rent_cents: i64,
    percentage: Option<Decimal>,
    starts_on: Date,
    previous_adjustment_on: Option<Date>,
}

impl From<&AdjustmentRow> for Adjustment {
    fn from(row: &AdjustmentRow) -> Self {
        Self {
            id: row.id,
            old_rent_cents: row.old_rent_cents,
            new_rent_cents: row.new_rent_cents,
            percentage: row.percentage.map(|percentage| percentage.normalize()),
            starts_on: row.starts_on,
            previous_adjustment_on: row.previous_adjustment_on,
        }
    }
}

pub(super) async fn read(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    rows: Vec<RentalRow>,
) -> Result<Vec<(RentedProperty, Rental)>, UseCaseError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let adjustments: Vec<AdjustmentRow> = sqlx::query_as(
        "SELECT * FROM properties.rental_adjustments \
         WHERE workspace_id = $1 AND rental_id = ANY ($2) AND undone_at IS NULL ORDER BY starts_on",
    )
    .bind(workspace_id)
    .bind(&ids)
    .fetch_all(conn)
    .await?;
    let of = |rental_id: Uuid| {
        let ours = adjustments.iter().filter(|row| row.rental_id == rental_id);
        ours.map(Adjustment::from).collect()
    };
    rows.into_iter()
        .map(|row| {
            let adjustments = of(row.id);
            row.read(adjustments)
        })
        .collect()
}

async fn repeated(conn: &mut PgConnection, one: &Rental) -> Result<Option<Rental>, UseCaseError> {
    let record = one.record();
    let rows: Vec<RentalRow> = sqlx::query_as(AssertSqlSafe(select("r.action_id = $2")))
        .bind(record.workspace_id)
        .bind(record.action_id)
        .fetch_all(&mut *conn)
        .await?;
    let Some((_, earlier)) = read(conn, record.workspace_id, rows).await?.pop() else {
        return Ok(None);
    };
    let whose = |rental: &Rental| {
        let record = rental.record();
        (record.property_id, record.registered_by_member_id)
    };
    match whose(&earlier) == whose(one) {
        true => Ok(Some(earlier)),
        false => Err(UseCaseError::NotFound("property rental")),
    }
}

/// What may change after it was registered, in the order of the columns of the statement.
macro_rules! bind_changeable {
    ($query:expr, $record:expr) => {{
        let terms = &$record.terms;
        let (cents, percentage, base) = match terms.management.as_ref().and_then(|one| one.fee) {
            Some(RentalFee::Amount(cents)) => (Some(cents), None, None),
            Some(RentalFee::Percentage(percentage, base)) => {
                (None, Some(percentage), Some(base.as_str()))
            }
            None => (None, None, None),
        };
        let management = terms.management.as_ref();
        $query
            .bind($record.version)
            .bind(terms.kind.as_str())
            .bind(terms.starts_on)
            .bind($record.term_started_on)
            .bind(terms.ends_on)
            .bind(terms.rent_cents)
            .bind(terms.condominium_fee_cents)
            .bind(terms.property_tax_cents)
            .bind(terms.due_day)
            .bind(terms.guarantee.map(|guarantee| guarantee.as_str()))
            .bind(terms.guarantee_ends_on)
            .bind(&terms.adjustment_index)
            .bind(terms.next_adjustment_on)
            .bind(management.map(|one| one.rent_receiver.as_str()))
            .bind(cents)
            .bind(percentage)
            .bind(base)
            .bind(management.and_then(|one| one.transfer_day))
            .bind(terms.brokerage_cents)
    }};
}

async fn insert_parties(conn: &mut PgConnection, rental: &Rental) -> Result<(), UseCaseError> {
    let record = rental.record();
    let (roles, ids): (Vec<_>, Vec<_>) = record
        .terms
        .parties()
        .map(|(role, id)| (role.as_str(), id))
        .unzip();
    let of_landlords = record.terms.shares();
    let shares = record.terms.parties().map(|(role, id)| {
        let share = of_landlords.get(&id).copied();
        share.filter(|_| role == RentalRole::Landlord)
    });
    let shares: Vec<Option<Decimal>> = shares.collect();
    sqlx::query(
        "INSERT INTO properties.rental_parties (workspace_id, rental_id, role, contact_id, share) \
         SELECT $1, $2, party.role, party.contact_id, party.share \
         FROM unnest($3::text[], $4::uuid[], $5::numeric[]) AS party (role, contact_id, share)",
    )
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(roles)
    .bind(ids)
    .bind(shares)
    .execute(conn)
    .await?;
    Ok(())
}

async fn save_adjustment(
    conn: &mut PgConnection,
    update: &RentalUpdate<'_>,
    change: &AdjustmentChange,
) -> Result<(), UseCaseError> {
    let record = update.rental.record();
    let one = match change {
        AdjustmentChange::Added(one) => one,
        AdjustmentChange::Undone(id) => {
            sqlx::query(
                "UPDATE properties.rental_adjustments SET undone_at = $4 \
                 WHERE workspace_id = $1 AND rental_id = $2 AND id = $3",
            )
            .bind(record.workspace_id)
            .bind(record.id)
            .bind(id)
            .bind(clock::now())
            .execute(conn)
            .await?;
            return Ok(());
        }
    };
    sqlx::query(
        "INSERT INTO properties.rental_adjustments (id, workspace_id, rental_id, old_rent_cents, \
         new_rent_cents, percentage, starts_on, previous_adjustment_on, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(one.id)
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(one.old_rent_cents)
    .bind(one.new_rent_cents)
    .bind(one.percentage)
    .bind(one.starts_on)
    .bind(one.previous_adjustment_on)
    .bind(clock::now())
    .execute(conn)
    .await?;
    Ok(())
}

pub(super) async fn save_charges(
    conn: &mut PgConnection,
    record: &RentalRecord,
    control: &MonthControl,
    member_id: Uuid,
) -> Result<(), UseCaseError> {
    let now = clock::now();
    sqlx::query(
        "UPDATE properties.rental_controls SET condominium_fee = $3, property_tax = $4, \
         updated_at = $5 WHERE workspace_id = $1 AND rental_id = $2",
    )
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(control.condominium_fee.map(ChargePayer::as_str))
    .bind(control.property_tax.map(ChargePayer::as_str))
    .bind(now)
    .execute(&mut *conn)
    .await?;
    for (position, one) in (0i32..).zip(&control.earlier) {
        sqlx::query(
            "INSERT INTO properties.rental_earlier_amounts (workspace_id, rental_id, position, \
             item, from_month, amount_cents, payer, member_id, created_at, fee_percentage, fee_base) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
             ON CONFLICT (workspace_id, rental_id, position) DO NOTHING",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(position)
        .bind(one.item.as_str())
        .bind(one.from.first_day())
        .bind(one.before.amount_cents)
        .bind(one.before.payer.map(ChargePayer::as_str))
        .bind(member_id)
        .bind(now)
        .bind(one.before.fee_percentage)
        .bind(one.before.fee_base.map(RentalFeeBase::as_str))
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn record_event(
    conn: &mut PgConnection,
    update: &RentalUpdate<'_>,
    adjustment: Option<&AdjustmentChange>,
) -> Result<(), UseCaseError> {
    let record = update.rental.record();
    if let Some(event) = &update.event {
        let is = |kind| event.kind == kind;
        let ending = record.ending.as_ref();
        let has_new_ending =
            is(RentalEventKind::Ended) || event.fields.contains(&RentalField::EndedOn);
        let ends_on = record.terms.ends_on;
        sqlx::query(
            "INSERT INTO properties.rental_events (id, workspace_id, rental_id, kind, fields, \
             adjustment_id, ends_on, ended_on, penalty_cents, member_id, occurred_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(Uuid::now_v7())
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(event.kind.as_str())
        .bind(
            event
                .fields
                .iter()
                .map(|field| field.as_str())
                .collect::<Vec<_>>(),
        )
        .bind(adjustment.map(|change| match change {
            AdjustmentChange::Added(one) => one.id,
            AdjustmentChange::Undone(id) => *id,
        }))
        .bind(ends_on.filter(|_| is(RentalEventKind::Renewed)))
        .bind(
            ending
                .filter(|_| has_new_ending)
                .map(|ending| ending.ended_on),
        )
        .bind(
            ending
                .filter(|_| is(RentalEventKind::Ended))
                .and_then(|ending| ending.penalty)
                .map(|[_, cents]| cents),
        )
        .bind(update.member_id)
        .bind(clock::now())
        .execute(&mut *conn)
        .await?;
        let told = [Told::Rental];
        tell_captor(&mut *conn, update.writer, record.property_id, &told).await?;
    }
    outbox::publish(conn, &update.audit).await
}

#[derive(sqlx::FromRow)]
struct ChangeRow {
    kind: String,
    fields: Vec<String>,
    adjustment_id: Option<Uuid>,
    ends_on: Option<Date>,
    ended_on: Option<Date>,
    penalty_cents: Option<i64>,
    member_id: Option<Uuid>,
    occurred_at: OffsetDateTime,
}

impl ChangeRow {
    fn read(self, adjustments: &[AdjustmentRow]) -> Result<RentalChange, UseCaseError> {
        let field = |field: &String| stored("rental_events.fields", RentalField::parse(field));
        let ours = |row: &&AdjustmentRow| Some(row.id) == self.adjustment_id;
        Ok(RentalChange {
            event: RentalEvent {
                kind: stored("rental_events.kind", RentalEventKind::parse(&self.kind))?,
                fields: self.fields.iter().map(field).collect::<Result<_, _>>()?,
            },
            adjustment: adjustments.iter().find(ours).map(Adjustment::from),
            ends_on: self.ends_on,
            ended_on: self.ended_on,
            penalty_cents: self.penalty_cents,
            member_id: self.member_id,
            occurred_at: self.occurred_at,
        })
    }
}

fn only_rentals(read: Vec<(RentedProperty, Rental)>) -> Vec<Rental> {
    read.into_iter().map(|(_, rental)| rental).collect()
}

#[async_trait]
impl RentalRepository for PostgresRentalRepository {
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Rental>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let sql = select("r.property_id = $2 AND r.id = $3 AND p.deleted_at IS NULL");
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(property_id)
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
        Ok(only_rentals(read(&mut conn, workspace_id, rows).await?).pop())
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<Rental>, u64), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.rentals WHERE workspace_id = $1 AND property_id = $2",
        )
        .bind(workspace_id)
        .bind(property_id)
        .fetch_one(&mut *conn)
        .await?;
        let sql = select(
            "r.property_id = $2 \
             ORDER BY r.ended_on IS NOT NULL, r.starts_on DESC, r.id DESC LIMIT $3 OFFSET $4",
        );
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(property_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *conn)
            .await?;
        let rentals = only_rentals(read(&mut conn, workspace_id, rows).await?);
        Ok((rentals, total.unsigned_abs()))
    }

    async fn find_in_force(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<Rental>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let sql = select("r.property_id = $2 AND r.ended_on IS NULL");
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(property_id)
            .fetch_all(&mut *conn)
            .await?;
        Ok(only_rentals(read(&mut conn, workspace_id, rows).await?).pop())
    }

    async fn is_free(&self, workspace_id: Uuid, property_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.owners \
             WHERE workspace_id = $1 AND property_id = $2) \
             AND NOT EXISTS (SELECT 1 FROM properties.rentals \
             WHERE workspace_id = $1 AND property_id = $2 AND ended_on IS NULL)",
        )
        .bind(workspace_id)
        .bind(property_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn find_repeated(&self, one: &Rental) -> Result<Option<Rental>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        repeated(&mut conn, one).await
    }

    async fn register(&self, update: RentalUpdate<'_>) -> Result<Rental, UseCaseError> {
        let record = update.rental.record();
        let mut tx = self.door.open(update.writer.actor).await?;
        self.hold(&mut tx, &update).await?;
        if let Some(earlier) = repeated(&mut tx, update.rental).await? {
            return Ok(earlier);
        }
        if has_rental_in_force(&mut tx, record.workspace_id, record.property_id).await? {
            return Err(UseCaseError::Refused(IN_FORCE.into()));
        }
        move_property(&mut tx, &update.property, update.member_id).await?;
        check_landlords(&mut tx, &update).await?;
        let query = sqlx::query(
            "INSERT INTO properties.rentals (id, workspace_id, property_id, action_id, \
             registered_by_member_id, created_at, version, kind, starts_on, term_started_on, \
             ends_on, rent_cents, condominium_fee_cents, property_tax_cents, due_day, guarantee, \
             guarantee_ends_on, adjustment_index, next_adjustment_on, rent_receiver, fee_cents, \
             fee_percentage, fee_base, transfer_day, brokerage_cents, shares_set_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, \
             $18, $19, $20, $21, $22, $23, $24, $25, $26) \
             ON CONFLICT (workspace_id, action_id) DO NOTHING",
        )
        .bind(record.id)
        .bind(record.workspace_id)
        .bind(record.property_id)
        .bind(record.action_id)
        .bind(record.registered_by_member_id)
        .bind(record.created_at);
        let inserted = bind_changeable!(query, record)
            .bind(record.shares_set_at)
            .execute(&mut *tx)
            .await?;
        // The same key, at the same instant, in another property.
        if inserted.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("property rental"));
        }
        insert_parties(&mut tx, update.rental).await?;
        record_event(&mut tx, &update, None).await?;
        tx.commit().await?;
        Ok(update.rental.clone())
    }

    async fn save(
        &self,
        update: RentalUpdate<'_>,
        before_version: i64,
        adjustment: Option<AdjustmentChange>,
    ) -> Result<(), UseCaseError> {
        let record = update.rental.record();
        let ending = record.ending.as_ref();
        let penalty = ending.and_then(|ending| ending.penalty);
        let event = update.event.as_ref();
        let changes_shares =
            event.is_some_and(|event| event.fields.contains(&RentalField::LandlordShares));
        let mut tx = self.door.open(update.writer.actor).await?;
        self.hold(&mut tx, &update).await?;
        let query = sqlx::query(
            "UPDATE properties.rentals SET version = $4, kind = $5, starts_on = $6, \
             term_started_on = $7, ends_on = $8, rent_cents = $9, condominium_fee_cents = $10, \
             property_tax_cents = $11, due_day = $12, guarantee = $13, guarantee_ends_on = $14, \
             adjustment_index = $15, next_adjustment_on = $16, rent_receiver = $17, \
             fee_cents = $18, fee_percentage = $19, fee_base = $20, transfer_day = $21, \
             brokerage_cents = $22, ended_on = $23, ending_reason = $24, \
             agreed_penalty_cents = $25, penalty_cents = $26, is_renewal_dismissed = $27, \
             shares_set_at = COALESCE($28, shares_set_at) \
             WHERE workspace_id = $1 AND id = $2 AND version = $3 \
             AND ($23::date IS NOT NULL OR NOT EXISTS (SELECT 1 FROM properties.rentals other \
             WHERE other.workspace_id = $1 AND other.property_id = rentals.property_id \
             AND other.id <> $2 AND other.ended_on IS NULL))",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(before_version);
        let written = bind_changeable!(query, record)
            .bind(ending.map(|ending| ending.ended_on))
            .bind(ending.and_then(|ending| ending.reason.as_ref()))
            .bind(penalty.map(|[agreed, _]| agreed))
            .bind(penalty.map(|[_, in_proportion]| in_proportion))
            .bind(record.is_renewal_dismissed)
            .bind(changes_shares.then(clock::now))
            .execute(&mut *tx)
            .await?;
        if written.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("property rental".into()));
        }
        move_property(&mut tx, &update.property, update.member_id).await?;
        check_landlords(&mut tx, &update).await?;
        sqlx::query(
            "DELETE FROM properties.rental_parties WHERE workspace_id = $1 AND rental_id = $2",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .execute(&mut *tx)
        .await?;
        insert_parties(&mut tx, update.rental).await?;
        if let Some(change) = &adjustment {
            save_adjustment(&mut tx, &update, change).await?;
        }
        if let Some(control) = &update.control {
            save_charges(&mut tx, record, control, update.member_id).await?;
        }
        record_event(&mut tx, &update, adjustment.as_ref()).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        writer: &Writer<'_>,
        rental: &Rental,
        property: PropertyMove,
        member_id: Uuid,
        mut changes: AuditChanges,
    ) -> Result<Vec<String>, UseCaseError> {
        let record = rental.record();
        let mut tx = self.door.open(writer.actor).await?;
        // A file on its way waits here too, so none is left without its rental.
        lock_in_agency(&mut tx, writer, record.property_id).await?;
        lock_property_of_a_mistake(&mut tx, record.workspace_id, record.property_id).await?;
        let files: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, storage_key FROM properties.rental_files WHERE workspace_id = $1 AND rental_id = $2 \
             ORDER BY id",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .fetch_all(&mut *tx)
        .await?;
        erase_months(&mut tx, record.workspace_id, record.id).await?;
        // The database takes the rows of its other tables with it: the API may not erase that history.
        let removed = sqlx::query(
            "DELETE FROM properties.rentals WHERE workspace_id = $1 AND id = $2 AND version = $3",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(record.version)
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("property rental".into()));
        }
        move_property(&mut tx, &property, member_id).await?;
        let (ids, keys): (Vec<_>, Vec<_>) = files.into_iter().unzip();
        if !ids.is_empty() {
            let ids: Vec<_> = ids.iter().map(Uuid::to_string).collect();
            changes = changes.value("rental_file_ids", ids);
        }
        let told = [Told::Rental];
        tell_captor(&mut tx, writer, record.property_id, &told).await?;
        let audit = rental_event(writer.actor, AuditAction::Deleted, rental, changes)?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(keys)
    }

    async fn list_changes(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<RentalChange>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.rental_events WHERE workspace_id = $1 AND rental_id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<ChangeRow> = sqlx::query_as(
            "SELECT * FROM properties.rental_events WHERE workspace_id = $1 AND rental_id = $2 \
             ORDER BY occurred_at DESC, id DESC LIMIT $3 OFFSET $4",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        // The history keeps the ones that were undone.
        let adjustments: Vec<AdjustmentRow> = sqlx::query_as(
            "SELECT * FROM properties.rental_adjustments WHERE workspace_id = $1 AND rental_id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let changes = rows.into_iter().map(|row| row.read(&adjustments));
        Ok((changes.collect::<Result<_, _>>()?, total.unsigned_abs()))
    }

    async fn list_with_dates_until(
        &self,
        seen: SeenBy,
        [soon, end, renewal]: [Date; 3],
    ) -> Result<Vec<(RentedProperty, Rental)>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let sql = select(&format!(
            "r.ended_on IS NULL AND p.deleted_at IS NULL AND {} \
             AND (least(r.next_adjustment_on, r.guarantee_ends_on) <= $2 OR r.ends_on <= $3 \
             OR (r.ends_on <= $4 AND r.kind = 'commercial' AND NOT r.is_renewal_dismissed))",
            seen_by("p", 5)
        ));
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(seen.workspace_id)
            .bind(soon)
            .bind(end)
            .bind(renewal);
        let rows = bind_seen!(rows, seen).fetch_all(&mut *conn).await?;
        read(&mut conn, seen.workspace_id, rows).await
    }

    async fn list_of_contact(
        &self,
        seen: SeenBy,
        contact_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<(RentedProperty, Rental)>, u64), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let theirs = format!(
            "EXISTS (SELECT 1 FROM properties.rental_parties mine \
             WHERE mine.workspace_id = r.workspace_id AND mine.rental_id = r.id \
             AND mine.contact_id = $2) AND {}",
            seen_by("p", 3)
        );
        let total = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM properties.rentals r JOIN properties.properties p \
             ON p.workspace_id = r.workspace_id AND p.id = r.property_id \
             WHERE r.workspace_id = $1 AND {theirs}"
        )))
        .bind(seen.workspace_id)
        .bind(contact_id);
        let total: i64 = bind_seen!(total, seen).fetch_one(&mut *conn).await?;
        let sql = select(&format!(
            "{theirs} ORDER BY r.starts_on DESC, r.id DESC LIMIT $5 OFFSET $6"
        ));
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(seen.workspace_id)
            .bind(contact_id);
        let rows = bind_seen!(rows, seen)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *conn)
            .await?;
        let rentals = read(&mut conn, seen.workspace_id, rows).await?;
        Ok((rentals, total.unsigned_abs()))
    }
}
