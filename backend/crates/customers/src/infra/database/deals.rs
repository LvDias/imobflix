use rust_decimal::Decimal;
use shared_kernel::{UseCaseError, clock};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::owner_notices::{self, Notice};
use super::scope::{sees_contact, sees_deal};
use super::{activities, contacts, departure_hold, hold_facts, stored};
use crate::application::audit::changed_deal_fields;
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityData, Closing, Deal, DealData, DealEnding, DealParty,
    HistoryChange, OwnerNoticeKind, Property,
};
use crate::enterprise::value_objects::{
    Fee, FeePercentage, LossReason, PartyRole, PropertyUse, StageKind,
};

#[derive(sqlx::FromRow)]
struct DealRow {
    id: Uuid,
    workspace_id: Uuid,
    version: i64,
    stage_id: Uuid,
    position: i64,
    property_id: Option<Uuid>,
    development_id: Option<Uuid>,
    floor_plan_id: Option<Uuid>,
    unit_id: Option<Uuid>,
    property_title: Option<String>,
    development: Option<String>,
    floor_plan: Option<String>,
    property_use: Option<String>,
    property_type: Option<String>,
    value_cents: Option<i64>,
    fee_cents: Option<i64>,
    fee_percentage: Option<Decimal>,
    contract_url: Option<String>,
    closing_id: Option<Uuid>,
    closed_on: Option<Date>,
    loss_reason: Option<String>,
    description: Option<String>,
    due_on: Option<Date>,
    external_reference: Option<String>,
    assignees: Vec<Uuid>,
    party_ids: Vec<Uuid>,
    party_roles: Vec<String>,
}

impl TryFrom<DealRow> for Deal {
    type Error = UseCaseError;

    fn try_from(row: DealRow) -> Result<Self, Self::Error> {
        let parties = row
            .party_ids
            .into_iter()
            .zip(&row.party_roles)
            .map(|(contact_id, role)| {
                stored("deal_parties.role", PartyRole::parse(role))
                    .map(|role| DealParty { contact_id, role })
            })
            .collect::<Result<_, _>>()?;
        let percentage = row
            .fee_percentage
            .map(|percentage| Fee::Percentage(FeePercentage::restore(percentage)));
        let data = DealData {
            stage_id: row.stage_id,
            position: row.position,
            property: Property {
                id: row.property_id,
                development_id: row.development_id,
                floor_plan_id: row.floor_plan_id,
                unit_id: row.unit_id,
                title: row.property_title,
                development: row.development,
                floor_plan: row.floor_plan,
                property_use: row
                    .property_use
                    .map(|value| stored("deals.property_use", PropertyUse::parse(&value)))
                    .transpose()?,
                property_type: row.property_type,
            },
            value_cents: row.value_cents,
            fee: row.fee_cents.map(Fee::Amount).or(percentage),
            contract_url: row.contract_url,
            ending: ending(row.closing_id, row.closed_on, row.loss_reason.as_deref())?,
            description: row.description,
            due_on: row.due_on,
            assignees: row.assignees,
            parties,
            external_reference: row.external_reference,
        };
        Ok(Deal::restore(row.id, row.workspace_id, row.version, data))
    }
}

pub fn ending(
    closing_id: Option<Uuid>,
    closed_on: Option<Date>,
    loss_reason: Option<&str>,
) -> Result<Option<DealEnding>, UseCaseError> {
    if let Some((id, closed_on)) = closing_id.zip(closed_on) {
        return Ok(Some(DealEnding::Closed(Closing { id, closed_on })));
    }
    loss_reason
        .map(|value| stored("deals.loss_reason", LossReason::parse(value)).map(DealEnding::Lost))
        .transpose()
}

struct ClosingColumns {
    fee_cents: Option<i64>,
    fee_percentage: Option<Decimal>,
    closing: Option<Closing>,
    loss_reason: Option<&'static str>,
}

impl From<&DealData> for ClosingColumns {
    fn from(data: &DealData) -> Self {
        let (fee_cents, fee_percentage) = match data.fee {
            Some(Fee::Amount(cents)) => (Some(cents), None),
            Some(Fee::Percentage(percentage)) => (None, Some(percentage.decimal())),
            None => (None, None),
        };
        let (closing, loss_reason) = match data.ending {
            Some(DealEnding::Closed(closing)) => (Some(closing), None),
            Some(DealEnding::Lost(reason)) => (None, Some(reason.as_str())),
            None => (None, None),
        };
        Self {
            fee_cents,
            fee_percentage,
            closing,
            loss_reason,
        }
    }
}

pub struct DealUpdate<'a> {
    pub scope: Scope,
    pub before: &'a Deal,
    pub after: &'a Deal,
    pub outcome: Option<HistoryChange>,
}

const SELECT: &str = "SELECT d.id, d.workspace_id, d.version, d.stage_id, d.position, d.property_id, d.development_id, d.floor_plan_id, d.unit_id, d.property_title, d.development, \
         d.floor_plan, d.property_use, d.property_type, d.value_cents, d.fee_cents, \
         d.fee_percentage, d.contract_url, d.closing_id, d.closed_on, d.loss_reason, d.description, d.due_on, \
         d.external_reference, \
         ARRAY(SELECT a.user_id FROM customers.deal_assignees a \
               WHERE a.workspace_id = d.workspace_id AND a.deal_id = d.id ORDER BY a.position) AS assignees, \
         ARRAY(SELECT p.contact_id FROM customers.deal_parties p \
               WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id ORDER BY p.position) AS party_ids, \
         ARRAY(SELECT p.role FROM customers.deal_parties p \
               WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id ORDER BY p.position) AS party_roles \
         FROM customers.deals d WHERE d.workspace_id = $1 AND d.id = $2";

pub async fn find(
    conn: &mut PgConnection,
    scope: Scope,
    id: Uuid,
) -> Result<Option<Deal>, UseCaseError> {
    let sees = sees_deal("d", 3);
    let sql = format!("{SELECT} AND d.deleted_at IS NULL AND {sees}");
    sqlx::query_as::<_, DealRow>(sqlx::AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(id)
        .bind(scope.only_user())
        .fetch_optional(conn)
        .await?
        .map(TryInto::try_into)
        .transpose()
}

pub async fn find_even_removed(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<Deal>, UseCaseError> {
    sqlx::query_as::<_, DealRow>(SELECT)
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .map(TryInto::try_into)
        .transpose()
}

pub async fn refuse_leaving_own_customer(
    conn: &mut PgConnection,
    scope: Scope,
    after: &Deal,
) -> Result<(), UseCaseError> {
    let Some(member_id) = scope
        .only_member()
        .filter(|_| after.data().assignees.is_empty())
    else {
        return Ok(());
    };
    let contact_ids: Vec<Uuid> = after.data().parties.iter().map(|p| p.contact_id).collect();
    let sees = sees_contact("contacts", 3);
    let is_own: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM customers.contacts \
         WHERE workspace_id = $1 AND id = ANY ($2) AND {sees})"
    )))
    .bind(scope.workspace_id())
    .bind(contact_ids)
    .bind(member_id)
    .fetch_one(conn)
    .await?;
    if is_own {
        return Err(UseCaseError::Refused(
            "Este negócio é de um cliente seu. Escolha outra pessoa antes de sair.".into(),
        ));
    }
    Ok(())
}

pub async fn hold(conn: &mut PgConnection, scope: Scope, id: Uuid) -> Result<(), UseCaseError> {
    let sees = sees_deal("d", 3);
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT 1 FROM customers.deals d \
         WHERE d.workspace_id = $1 AND d.id = $2 AND d.deleted_at IS NULL AND {sees} FOR SHARE"
    )))
    .bind(scope.workspace_id())
    .bind(id)
    .bind(scope.only_user())
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(UseCaseError::NotFound("deal"))?;
    refuse_erased(conn, scope.workspace_id(), id).await
}

pub async fn refuse_erased(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), UseCaseError> {
    let everybody_is_gone: Option<bool> = sqlx::query_scalar(
        "SELECT bool_and(c.anonymized_at IS NOT NULL) FROM customers.deal_parties p \
         JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
         WHERE p.workspace_id = $1 AND p.deal_id = $2",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_one(conn)
    .await?;
    if everybody_is_gone == Some(true) {
        return Err(UseCaseError::Refused(
            "Os dados deste negócio foram apagados a pedido da pessoa.".into(),
        ));
    }
    Ok(())
}

pub async fn insert(
    conn: &mut PgConnection,
    scope: Scope,
    deal: &Deal,
    author_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let data = deal.data();
    let people = contact_ids(&data.parties);
    contacts::hold(conn, scope, &people).await?;
    departure_hold::refuse_another_deal(conn, scope.workspace_id(), &people).await?;
    let stage_kind = hold_stage(conn, deal.workspace_id(), data.stage_id)
        .await?
        .kind;
    let columns = ClosingColumns::from(data);
    sqlx::query(
        "INSERT INTO customers.deals (id, workspace_id, version, stage_id, position, property_title, \
         development, floor_plan, property_use, property_type, value_cents, description, due_on, \
         external_reference, created_at, updated_at, fee_cents, fee_percentage, contract_url, closing_id, \
         closed_on, loss_reason, property_id, development_id, floor_plan_id, simple_stage_since) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $15, $16, $17, $18, \
         $19, $20, $21, $22, $23, $24, $15)",
    )
    .bind(deal.id())
    .bind(deal.workspace_id())
    .bind(deal.version())
    .bind(data.stage_id)
    .bind(data.position)
    .bind(&data.property.title)
    .bind(&data.property.development)
    .bind(&data.property.floor_plan)
    .bind(data.property.property_use.map(PropertyUse::as_str))
    .bind(&data.property.property_type)
    .bind(data.value_cents)
    .bind(&data.description)
    .bind(data.due_on)
    .bind(&data.external_reference)
    .bind(now)
    .bind(columns.fee_cents)
    .bind(columns.fee_percentage)
    .bind(&data.contract_url)
    .bind(columns.closing.map(|closing| closing.id))
    .bind(columns.closing.map(|closing| closing.closed_on))
    .bind(columns.loss_reason)
    .bind(data.property.id)
    .bind(data.property.development_id)
    .bind(data.property.floor_plan_id)
    .execute(&mut *conn)
    .await?;
    insert_parties(conn, deal).await?;
    insert_assignees(conn, deal).await?;
    hold_facts::stage_reached(conn, scope, deal.id(), None, stage_kind, now).await?;
    write_history(conn, deal, vec![HistoryChange::DealCreated], author_id, now).await
}

pub async fn update(
    conn: &mut PgConnection,
    update: DealUpdate<'_>,
    author_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let DealUpdate {
        scope,
        before,
        after,
        outcome,
    } = update;
    let (workspace_id, data) = (before.workspace_id(), after.data());
    let mut history = after.history_since(before);
    let parties_changed = before.data().parties != data.parties;
    if parties_changed {
        let [old, new] = [before.data(), data].map(|data| contact_ids(&data.parties));
        contacts::hold_parties(conn, scope, &old, &new).await?;
        let mut added = new;
        added.retain(|id| !old.contains(id));
        departure_hold::refuse_another_deal(conn, workspace_id, &added).await?;
        refuse_main_of_another_owner(conn, before, after).await?;
    }
    let mut kinds = None;
    let mut simple_since = None;
    if before.data().stage_id != data.stage_id {
        let from = named_stage(conn, workspace_id, before.data().stage_id).await?;
        let to = hold_stage(conn, workspace_id, data.stage_id).await?;
        kinds = Some([from.kind, to.kind]);
        // Who only reads the simple stage is not told of a move inside it.
        simple_since = (from.simple != to.simple).then_some(now);
        let (from, to) = (from.name, to.name);
        if outcome.is_none() {
            history.insert(0, HistoryChange::StageChanged { from, to, kinds });
        }
    }
    let ending = outcome.as_ref().and_then(|outcome| match outcome {
        HistoryChange::DealClosed { .. } => Some(OwnerNoticeKind::DealClosed),
        HistoryChange::DealLost { .. } => Some(OwnerNoticeKind::DealLost),
        HistoryChange::DealReopened { .. } => Some(OwnerNoticeKind::DealReopened),
        _ => None,
    });
    history.extend(outcome);
    let stays = before.data().stage_id == data.stage_id && before.data().position == data.position;
    let columns = ClosingColumns::from(data);
    let updated = sqlx::query(
        "UPDATE customers.deals SET version = $4, stage_id = $5, \
         position = coalesce($6, position), property_title = $7, \
         development = $8, floor_plan = $9, property_use = $10, property_type = $11, value_cents = $12, \
         description = $13, due_on = $14, external_reference = $15, updated_at = $16, \
         fee_cents = $17, fee_percentage = $18, contract_url = $19, closing_id = $20, closed_on = $21, \
         loss_reason = $22, property_id = $23, development_id = $24, floor_plan_id = $25, \
         simple_stage_since = coalesce($26, simple_stage_since), \
         lost_on = CASE WHEN $22::text IS NULL THEN NULL WHEN loss_reason IS NULL THEN $27 ELSE lost_on END, \
         unit_id = $28 \
         WHERE workspace_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(before.id())
    .bind(before.version())
    .bind(after.version())
    .bind(data.stage_id)
    .bind((!stays).then_some(data.position))
    .bind(&data.property.title)
    .bind(&data.property.development)
    .bind(&data.property.floor_plan)
    .bind(data.property.property_use.map(PropertyUse::as_str))
    .bind(&data.property.property_type)
    .bind(data.value_cents)
    .bind(&data.description)
    .bind(data.due_on)
    .bind(&data.external_reference)
    .bind(now)
    .bind(columns.fee_cents)
    .bind(columns.fee_percentage)
    .bind(&data.contract_url)
    .bind(columns.closing.map(|closing| closing.id))
    .bind(columns.closing.map(|closing| closing.closed_on))
    .bind(columns.loss_reason)
    .bind(data.property.id)
    .bind(data.property.development_id)
    .bind(data.property.floor_plan_id)
    .bind(simple_since)
    .bind(clock::business_date(now))
    .bind(data.property.unit_id)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("deal".into()));
    }
    if parties_changed {
        sqlx::query("DELETE FROM customers.deal_parties WHERE workspace_id = $1 AND deal_id = $2")
            .bind(workspace_id)
            .bind(before.id())
            .execute(&mut *conn)
            .await?;
        insert_parties(conn, after).await?;
    }
    if before.data().assignees != data.assignees {
        sqlx::query(
            "DELETE FROM customers.deal_assignees WHERE workspace_id = $1 AND deal_id = $2",
        )
        .bind(workspace_id)
        .bind(before.id())
        .execute(&mut *conn)
        .await?;
        insert_assignees(conn, after).await?;
    }
    if let Some([from, to]) = kinds {
        hold_facts::stage_reached(conn, scope, before.id(), Some(from), to, now).await?;
    }
    history.extend(tell_owner(conn, scope, before, after, ending, now).await?);
    write_history(conn, after, history, author_id, now).await
}

/// What the history already tells on its own line.
const TOLD_APART: [&str; 6] = [
    "stage_id",
    "closed_on",
    "loss_reason",
    "value_cents",
    "assignees",
    "parties",
];

async fn tell_owner(
    conn: &mut PgConnection,
    scope: Scope,
    before: &Deal,
    after: &Deal,
    ending: Option<OwnerNoticeKind>,
    now: OffsetDateTime,
) -> Result<Option<HistoryChange>, UseCaseError> {
    let Some(main) = after.main_contact_id() else {
        return Ok(None);
    };
    if scope.agency_member_id().is_none() {
        return Ok(None);
    }
    let mut fields = changed_deal_fields(before, after);
    let has_moved = fields.iter().any(|field| field == "stage_id");
    fields.retain(|field| !TOLD_APART[..3].contains(&field.as_str()));
    let assignees = &after.data().assignees;
    let removed: Vec<Uuid> = before
        .data()
        .assignees
        .iter()
        .copied()
        .filter(|user_id| !assignees.contains(user_id))
        .collect();
    let moved = ending.or(has_moved.then_some(OwnerNoticeKind::DealMoved));
    let edited = (!fields.is_empty()).then_some(OwnerNoticeKind::DealEdited);
    let mut is_told = false;
    for kind in [moved, edited].into_iter().flatten() {
        let is_edit = kind == OwnerNoticeKind::DealEdited;
        let notice = Notice {
            deal_id: Some(after.id()),
            fields: if is_edit { &fields[..] } else { &[] },
            removed_user_ids: if is_edit { &removed[..] } else { &[] },
            previous: None,
        };
        is_told = owner_notices::tell_owner(conn, scope, main, kind, notice, now).await?;
    }
    fields.retain(|field| !TOLD_APART.contains(&field.as_str()));
    Ok((is_told && !fields.is_empty()).then_some(HistoryChange::DealEdited { fields }))
}

pub async fn remove(
    conn: &mut PgConnection,
    scope: Scope,
    deal: &Deal,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    if let Some(main) = deal.main_contact_id()
        && contacts::is_brought_by_another(conn, scope, main).await?
    {
        departure_hold::refuse_removal(conn, deal).await?;
        return Err(UseCaseError::Refused(
            "O cliente deste negócio foi trazido por outra pessoa. Só ela pode remover.".into(),
        ));
    }
    let removed = sqlx::query(
        "UPDATE customers.deals SET deleted_at = $4, updated_at = $4, version = version + 1 \
         WHERE workspace_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL",
    )
    .bind(deal.workspace_id())
    .bind(deal.id())
    .bind(deal.version())
    .bind(now)
    .execute(&mut *conn)
    .await?;
    if removed.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("deal".into()));
    }
    // With the deal locked: a departure at this instant already wrote its list, or waits.
    departure_hold::refuse_removal(conn, deal).await?;
    let by = scope.agency_member_id();
    hold_facts::end_all(conn, deal.workspace_id(), &[deal.id()], by, now).await
}

async fn refuse_main_of_another_owner(
    conn: &mut PgConnection,
    before: &Deal,
    after: &Deal,
) -> Result<(), UseCaseError> {
    let mains = [before.main_contact_id(), after.main_contact_id()];
    if mains[0] == mains[1] {
        return Ok(());
    }
    // SKIP LOCKED: waiting for a contact with the deal locked could deadlock with a merge.
    let (found, owners): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(DISTINCT coalesce(owner_member_id::text, '')) FROM ( \
         SELECT owner_member_id FROM customers.contacts \
         WHERE workspace_id = $1 AND id = ANY ($2) FOR SHARE SKIP LOCKED) mains",
    )
    .bind(before.workspace_id())
    .bind(mains)
    .fetch_one(conn)
    .await?;
    if found < 2 {
        return Err(UseCaseError::Conflict("contact".into()));
    }
    if owners > 1 {
        return Err(UseCaseError::Refused(
            "O cliente principal deste negócio não pode passar a ser um cliente de outra origem. \
             Crie outro negócio para esse cliente."
                .into(),
        ));
    }
    Ok(())
}

pub async fn save_merged_parties(
    conn: &mut PgConnection,
    before: &Deal,
    after: &Deal,
    [kept, removed]: [Uuid; 2],
    author_id: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    refuse_main_of_another_owner(conn, before, after).await?;
    let updated = sqlx::query(
        "UPDATE customers.deals SET version = $4, updated_at = $5 \
         WHERE workspace_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL",
    )
    .bind(before.workspace_id())
    .bind(before.id())
    .bind(before.version())
    .bind(after.version())
    .bind(now)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("deal".into()));
    }
    let position: Option<i32> = sqlx::query_scalar(
        "WITH gone AS (DELETE FROM customers.deal_parties \
         WHERE workspace_id = $1 AND deal_id = $2 AND contact_id = ANY ($3) RETURNING position) \
         SELECT min(position) FROM gone",
    )
    .bind(before.workspace_id())
    .bind(before.id())
    .bind([kept, removed])
    .fetch_one(&mut *conn)
    .await?;
    let role = after
        .data()
        .parties
        .iter()
        .find(|party| party.contact_id == kept)
        .map(|party| party.role.as_str());
    sqlx::query(
        "INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(before.workspace_id())
    .bind(before.id())
    .bind(kept)
    .bind(role)
    .bind(position)
    .execute(&mut *conn)
    .await?;
    let mut history = after.history_since(before);
    history.retain(|change| matches!(change, HistoryChange::PartyRoleChanged { .. }));
    write_history(conn, after, history, Some(author_id), now).await
}

fn contact_ids(parties: &[DealParty]) -> Vec<Uuid> {
    parties.iter().map(|party| party.contact_id).collect()
}

#[derive(sqlx::FromRow)]
struct StageRow {
    name: String,
    kind: String,
    simple_stage: String,
}

struct NamedStage {
    name: String,
    kind: StageKind,
    simple: String,
}

impl TryFrom<StageRow> for NamedStage {
    type Error = UseCaseError;

    fn try_from(row: StageRow) -> Result<Self, Self::Error> {
        Ok(Self {
            kind: stored("stages.kind", StageKind::parse(&row.kind))?,
            name: row.name,
            simple: row.simple_stage,
        })
    }
}

async fn hold_stage(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    stage_id: Uuid,
) -> Result<NamedStage, UseCaseError> {
    let stage: StageRow = sqlx::query_as(
        "SELECT name, kind, simple_stage FROM customers.stages \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(workspace_id)
    .bind(stage_id)
    .fetch_optional(conn)
    .await?
    .ok_or(UseCaseError::NotFound("stage"))?;
    stage.try_into()
}

async fn named_stage(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    stage_id: Uuid,
) -> Result<NamedStage, UseCaseError> {
    let stage: StageRow = sqlx::query_as(
        "SELECT name, kind, simple_stage FROM customers.stages WHERE workspace_id = $1 AND id = $2",
    )
    .bind(workspace_id)
    .bind(stage_id)
    .fetch_one(conn)
    .await?;
    stage.try_into()
}

async fn insert_parties(conn: &mut PgConnection, deal: &Deal) -> Result<(), UseCaseError> {
    let data = deal.data();
    let roles: Vec<&str> = data
        .parties
        .iter()
        .map(|party| party.role.as_str())
        .collect();
    sqlx::query(
        "INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
         SELECT $1, $2, contact_id, role, position \
         FROM unnest($3::uuid[], $4::text[]) WITH ORDINALITY AS party (contact_id, role, position)",
    )
    .bind(deal.workspace_id())
    .bind(deal.id())
    .bind(contact_ids(&data.parties))
    .bind(roles)
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_assignees(conn: &mut PgConnection, deal: &Deal) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
         SELECT $1, $2, user_id, position \
         FROM unnest($3::uuid[]) WITH ORDINALITY AS assignee (user_id, position)",
    )
    .bind(deal.workspace_id())
    .bind(deal.id())
    .bind(&deal.data().assignees)
    .execute(conn)
    .await?;
    Ok(())
}

async fn write_history(
    conn: &mut PgConnection,
    deal: &Deal,
    changes: Vec<HistoryChange>,
    author_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    for change in changes {
        let data = ActivityData {
            author_id,
            occurred_at: now,
            content: ActivityContent::History {
                deal_id: Some(deal.id()),
                change,
            },
        };
        activities::insert(conn, &Activity::new(deal.workspace_id(), data, now)?).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use sqlx::PgPool;
    use time::macros::date;

    use super::*;
    use crate::enterprise::entities::Stage;
    use crate::enterprise::value_objects::LossReason;
    use crate::infra::database::stages;
    use crate::test_support::{activities_of_deal, deal_data, insert_contact, insert_deal};

    async fn stages(pool: &PgPool, workspace_id: Uuid) -> Vec<Stage> {
        let mut conn = pool.acquire().await.unwrap();
        stages::list(&mut conn, workspace_id, false).await.unwrap()
    }

    async fn save(
        pool: &PgPool,
        before: &Deal,
        after: &Deal,
        outcome: Option<HistoryChange>,
        author_id: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        let change = DealUpdate {
            scope: Scope::everything_in(before.workspace_id()),
            before,
            after,
            outcome,
        };
        let mut tx = pool.begin().await.unwrap();
        update(&mut tx, change, author_id, clock::now()).await?;
        tx.commit().await.unwrap();
        Ok(())
    }

    fn history(activities: &[Activity]) -> Vec<HistoryChange> {
        activities
            .iter()
            .filter_map(|activity| match &activity.data().content {
                ActivityContent::History { change, .. } => Some(change.clone()),
                ActivityContent::Record { .. } => None,
            })
            .collect()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn every_change_writes_its_history_with_author_in_the_same_transaction(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
        let stages = stages(&pool, workspace_id).await;
        let created = insert_deal(&pool, &[&ana]).await;
        let author = Some(Uuid::now_v7());
        let co_buyer = DealParty {
            contact_id: bia.id(),
            role: PartyRole::CoBuyer,
        };
        let moved = created
            .updated(DealData {
                stage_id: stages[2].id(),
                position: 7,
                property: Property {
                    development_id: Some(Uuid::now_v7()),
                    floor_plan_id: Some(Uuid::now_v7()),
                    unit_id: Some(Uuid::now_v7()),
                    id: None,
                    title: Some("Casa Inventada".into()),
                    development: Some("Residencial".into()),
                    floor_plan: Some("Tipo A".into()),
                    property_use: Some(PropertyUse::Residential),
                    property_type: Some("Casa".into()),
                },
                value_cents: Some(35_000_000),
                fee: Some(Fee::Percentage(FeePercentage::parse("2.6").unwrap())),
                contract_url: Some("https://exemplo.com/contrato".into()),
                ending: None,
                description: Some("Texto".into()),
                due_on: Some(date!(2027 - 01 - 10)),
                assignees: vec![Uuid::now_v7(), Uuid::now_v7()],
                parties: vec![created.data().parties[0], co_buyer],
                external_reference: Some("PLANILHA-7".into()),
            })
            .unwrap();

        let mut tx = pool.begin().await.unwrap();
        let change = DealUpdate {
            scope: Scope::everything_in(created.workspace_id()),
            before: &created,
            after: &moved,
            outcome: None,
        };
        update(&mut tx, change, author, clock::now()).await.unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(
            history(&activities_of_deal(&pool, workspace_id, created.id()).await),
            [HistoryChange::DealCreated]
        );

        save(&pool, &created, &moved, None, author).await.unwrap();

        let mut conn = pool.acquire().await.unwrap();
        let found = find(&mut conn, Scope::everything_in(workspace_id), created.id())
            .await
            .unwrap();
        assert!(found == Some(moved.clone()));
        let activities = activities_of_deal(&pool, workspace_id, created.id()).await;
        assert!(
            activities[1..]
                .iter()
                .all(|activity| activity.data().author_id == author)
        );
        assert_eq!(
            history(&activities)[1..],
            [
                HistoryChange::StageChanged {
                    from: "Novo".into(),
                    to: "Visita".into(),
                    kinds: Some([StageKind::New, StageKind::Open]),
                },
                HistoryChange::ValueChanged {
                    from: None,
                    to: Some(35_000_000)
                },
                HistoryChange::AssigneeAdded {
                    user_id: moved.data().assignees[0]
                },
                HistoryChange::AssigneeAdded {
                    user_id: moved.data().assignees[1]
                },
                HistoryChange::PartyAdded {
                    contact_id: bia.id(),
                    role: PartyRole::CoBuyer
                },
            ]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_outcome_takes_the_place_of_the_stage_change(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let stages = stages(&pool, workspace_id).await;
        let deal = insert_deal(&pool, &[&ana]).await;
        let lost = deal
            .updated(DealData {
                stage_id: stages[6].id(),
                ..deal.data().clone()
            })
            .unwrap();
        let outcome = HistoryChange::DealLost {
            reason: Some(LossReason::Price),
            text: None,
        };

        save(&pool, &deal, &lost, Some(outcome.clone()), None)
            .await
            .unwrap();

        let activities = activities_of_deal(&pool, workspace_id, deal.id()).await;
        assert_eq!(history(&activities), [HistoryChange::DealCreated, outcome]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_stale_version_is_409_and_another_workspace_reaches_nothing(pool: PgPool) {
        let [workspace_id, other] = [Uuid::now_v7(), Uuid::now_v7()];
        let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let foreign = insert_contact(&pool, other, "Bia Inventada").await;
        let foreign_stage = stages(&pool, other).await[0].id();
        let deal = insert_deal(&pool, &[&ana]).await;
        let first = deal
            .updated(DealData {
                value_cents: Some(1),
                ..deal.data().clone()
            })
            .unwrap();
        save(&pool, &deal, &first, None, None).await.unwrap();

        let stale = save(&pool, &deal, &first, None, None).await.unwrap_err();
        assert_eq!(stale.status().as_u16(), 409);

        let intruder = Deal::restore(deal.id(), other, first.version(), first.data().clone());
        let refused = save(&pool, &intruder, &intruder, None, None).await;
        assert_eq!(refused.unwrap_err().status().as_u16(), 409);
        let foreign_party = DealParty {
            contact_id: foreign.id(),
            role: PartyRole::Buyer,
        };
        for data in [
            DealData {
                stage_id: foreign_stage,
                ..first.data().clone()
            },
            DealData {
                parties: vec![foreign_party],
                ..first.data().clone()
            },
        ] {
            let after = first.updated(data.clone()).unwrap();
            let error = save(&pool, &first, &after, None, None).await.unwrap_err();
            assert_eq!(error.status().as_u16(), 404);
            let created = Deal::new(workspace_id, data).unwrap();
            let mut tx = pool.begin().await.unwrap();
            let error = insert(
                &mut tx,
                Scope::everything_in(created.workspace_id()),
                &created,
                None,
                clock::now(),
            )
            .await;
            assert_eq!(error.unwrap_err().status().as_u16(), 404);
        }

        let mut conn = pool.acquire().await.unwrap();
        assert!(
            find(&mut conn, Scope::everything_in(other), deal.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            hold(&mut conn, Scope::everything_in(other), deal.id())
                .await
                .is_err()
        );
        assert!(
            hold(&mut conn, Scope::everything_in(workspace_id), deal.id())
                .await
                .is_ok()
        );
        let found = find(&mut conn, Scope::everything_in(workspace_id), deal.id())
            .await
            .unwrap();
        assert!(found == Some(first));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_contact_being_removed_cannot_enter_a_deal(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let stage_id = stages(&pool, workspace_id).await[0].id();
        let mut removal = pool.begin().await.unwrap();
        sqlx::query("UPDATE customers.contacts SET deleted_at = now() WHERE id = $1")
            .bind(ana.id())
            .execute(&mut *removal)
            .await
            .unwrap();
        let deal = Deal::new(workspace_id, deal_data(stage_id, &[&ana])).unwrap();
        let creation = tokio::spawn({
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.unwrap();
                insert(
                    &mut tx,
                    Scope::everything_in(deal.workspace_id()),
                    &deal,
                    None,
                    clock::now(),
                )
                .await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!creation.is_finished());

        removal.commit().await.unwrap();

        assert!(matches!(
            creation.await.unwrap(),
            Err(UseCaseError::NotFound("contact"))
        ));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_update_that_keeps_the_parties_never_deadlocks_with_a_removal(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let deal = insert_deal(&pool, &[&ana]).await;
        let mut removal = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(ana.id())
            .execute(&mut *removal)
            .await
            .unwrap();
        let valued = deal
            .updated(DealData {
                value_cents: Some(1),
                ..deal.data().clone()
            })
            .unwrap();
        let change = tokio::spawn({
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.unwrap();
                let change = DealUpdate {
                    scope: Scope::everything_in(deal.workspace_id()),
                    before: &deal,
                    after: &valued,
                    outcome: None,
                };
                update(&mut tx, change, None, clock::now()).await?;
                tx.commit().await.map_err(UseCaseError::from)
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;

        let attached = sqlx::query(
            "SELECT 1 FROM customers.deals d JOIN customers.deal_parties p ON p.deal_id = d.id \
             WHERE p.contact_id = $1 FOR UPDATE OF d",
        )
        .bind(ana.id())
        .execute(&mut *removal)
        .await;
        let removed = match attached {
            Ok(_) => removal.commit().await.map_err(UseCaseError::from),
            Err(error) => Err(error.into()),
        };

        assert!(removed.is_ok(), "removal: {removed:?}");
        let changed = change.await.unwrap();
        assert!(changed.is_ok(), "change: {changed:?}");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_contact_locked_by_a_removal_stops_only_changes_of_its_party(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
        let deal = insert_deal(&pool, &[&ana, &bia]).await;
        let mut removal = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(ana.id())
            .execute(&mut *removal)
            .await
            .unwrap();

        let valued = deal
            .updated(DealData {
                value_cents: Some(1),
                assignees: vec![Uuid::now_v7()],
                ..deal.data().clone()
            })
            .unwrap();
        save(&pool, &deal, &valued, None, None).await.unwrap();

        let without_ana = valued
            .updated(DealData {
                parties: vec![valued.data().parties[1]],
                ..valued.data().clone()
            })
            .unwrap();
        let leaving = tokio::spawn({
            let pool = pool.clone();
            async move { save(&pool, &valued, &without_ana, None, None).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(!leaving.is_finished());
        sqlx::query("SELECT 1 FROM customers.deals WHERE id = $1 FOR UPDATE NOWAIT")
            .bind(deal.id())
            .execute(&mut *removal)
            .await
            .unwrap();

        removal.commit().await.unwrap();

        leaving.await.unwrap().unwrap();
    }
}
