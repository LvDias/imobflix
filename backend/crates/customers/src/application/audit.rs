use serde_json::{Value, json};
use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, Channel, OutboxEvent, UseCaseError,
};
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::application::repositories::traits::{
    ArrivalStep, CustomerRequestKind, Erased, LabelTarget, ReferralChange, ReferralStep,
    RequestStep, ShownToErase,
};
use crate::application::repositories::traits::{ErasureChange, SettledErasure, SettlementKey};
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityTarget, ChecklistItem, Contact, ContactData,
    ContactDocument, ContractTemplate, Deal, DealData, DealEnding, DealParty, ErasureStatus,
    ErasureTarget, FollowUp, Label, Lead, LeadForm, RequestStatus, Stage,
};
use crate::enterprise::value_objects::{FunnelKind, LeadSource, PropertyUse, SiteAddress};

pub fn contact_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&Contact>,
    after: &Contact,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = contact_changes(before, after);
    AuditEntry::new(actor, action, "contact", after.id(), changes).into_event(actor.workspace_id())
}

pub fn contact_revealed(
    actor: &Actor,
    contact_id: Uuid,
    field: &str,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("field", field);
    AuditEntry::new(actor, AuditAction::Revealed, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

/// Neither the name nor a number: only that it came back.
pub fn contact_restored(actor: &Actor, contact_id: Uuid) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("restored", true);
    AuditEntry::new(actor, AuditAction::Updated, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

pub fn contact_assigned(
    actor: &Actor,
    contact_id: Uuid,
    before: Option<Uuid>,
    after: Option<Uuid>,
) -> Result<OutboxEvent, UseCaseError> {
    let [before, after] = [before, after].map(|member| member.map(|id| id.to_string()));
    let changes = AuditChanges::new()
        .value("previous_assignee_member_id", before)
        .value("assignee_member_id", after);
    AuditEntry::new(actor, AuditAction::Updated, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

/// The ids and the names of what changed, never the note, a reason or a name.
pub fn referral_event(actor: &Actor, change: ReferralChange) -> Result<OutboxEvent, UseCaseError> {
    let (step, fields): (_, &[&str]) = match change.step {
        ReferralStep::Recorded => ("recorded", &["referrer_id", "note"]),
        ReferralStep::Changed => ("changed", &["referrer_id", "note"]),
        ReferralStep::NoteChanged => ("changed", &["note"]),
        ReferralStep::Removed => ("removed", &["referrer_id", "note"]),
        ReferralStep::Invalidated => ("marked_not_valid", &["is_valid"]),
        ReferralStep::Validated => ("marked_valid", &["is_valid"]),
    };
    let id = |id: Option<Uuid>| id.map(|id| id.to_string());
    let changes = AuditChanges::new()
        .value("referral", step)
        .value("referral_fields", json!(fields))
        .value("previous_referrer_id", id(change.previous_referrer_id))
        .value("referrer_id", id(change.referrer_id));
    let contact_id = change.contact_id;
    AuditEntry::new(actor, AuditAction::Updated, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

/// The names of the fields of what the customer looks for, never a value.
pub fn property_search_event(
    actor: &Actor,
    contact_id: Uuid,
    fields: &[&'static str],
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("property_search_fields", json!(fields));
    AuditEntry::new(actor, AuditAction::Updated, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

pub struct ContactAtDeparture<'a> {
    pub contact_id: Uuid,
    /// It waits in the agency for a deal.
    pub is_held: bool,
    pub fields: Vec<&'a str>,
    pub document_ids: Vec<Uuid>,
    pub deal_ids: Vec<Uuid>,
}

/// The names of what goes, never a value, nor anything of another account.
pub fn contact_departed(
    actor: &Actor,
    contact: &ContactAtDeparture<'_>,
) -> Result<OutboxEvent, UseCaseError> {
    let status = if contact.is_held { "held" } else { "left" };
    let changes = AuditChanges::new()
        .value("departure", status)
        .value("fields", json!(contact.fields))
        .value("document_ids", json!(contact.document_ids))
        .value("deal_ids", json!(contact.deal_ids));
    AuditEntry::new(
        actor,
        AuditAction::Updated,
        "contact",
        contact.contact_id,
        changes,
    )
    .into_event(actor.workspace_id())
}

/// How a deal that stayed because of a broker who left stopped being held.
pub fn hold_ended(
    actor: &Actor,
    deal_id: Uuid,
    departure_ids: &[Uuid],
    ended_as: &str,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new()
        .value("hold", ended_as)
        .value("hold_of", json!(departure_ids));
    AuditEntry::new(actor, AuditAction::Updated, "deal", deal_id, changes)
        .into_event(actor.workspace_id())
}

/// What the agency or the person who left recorded about a deal of the departure, without the amount or the reason.
pub fn deal_settled(
    actor: &Actor,
    key: SettlementKey,
    about: &str,
    step: &str,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new()
        .value(about, step)
        .value("departure_id", json!(key.departure_id));
    AuditEntry::new(actor, AuditAction::Updated, "deal", key.deal_id, changes)
        .into_event(actor.workspace_id())
}

/// The number typed is never recorded, only who was found.
pub fn departed_customers_searched(
    actor: &Actor,
    found: &[Uuid],
) -> Result<OutboxEvent, UseCaseError> {
    let found: Vec<String> = found.iter().map(Uuid::to_string).collect();
    let changes = AuditChanges::new().value("contact_ids", found);
    let entity = "departed_customer_search";
    AuditEntry::new(
        actor,
        AuditAction::Consulted,
        entity,
        Uuid::now_v7(),
        changes,
    )
    .into_event(actor.workspace_id())
}

/// The same for a customer who arrived and for one who waits.
pub fn customer_request_recorded(
    actor: &Actor,
    contact_id: Uuid,
    request_id: Uuid,
    kind: CustomerRequestKind,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new()
        .value("customer_request", kind.as_str())
        .value("customer_request_id", request_id.to_string());
    AuditEntry::new(actor, AuditAction::Updated, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

/// The reason of a refusal is not in the audit: it stays in the request.
pub fn customer_request_answered(
    actor: &Actor,
    contact_id: Uuid,
    request_id: Uuid,
    answer: &str,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new()
        .value("customer_request_answer", answer)
        .value("customer_request_id", request_id.to_string());
    AuditEntry::new(actor, AuditAction::Updated, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

/// Nobody signed in did it, and it says nothing of the account they came from.
pub fn contact_arrived(
    workspace_id: Uuid,
    contact_id: Uuid,
    fields: &[&str],
    document_ids: &[Uuid],
    deal_ids: &[Uuid],
) -> Result<OutboxEvent, UseCaseError> {
    let actor = Actor::new(Uuid::nil(), workspace_id, Vec::new(), Channel::System);
    let changes = AuditChanges::new()
        .value("arrival", true)
        .value("fields", json!(fields))
        .value("document_ids", json!(document_ids))
        .value("deal_ids", json!(deal_ids));
    AuditEntry::new(&actor, AuditAction::Created, "contact", contact_id, changes)
        .into_event(workspace_id)
}

/// By the term, in nobody's name. The event does not say where the customer went.
pub fn original_erased(
    workspace_id: Uuid,
    contact_id: Uuid,
    erased: &Erased,
) -> Result<OutboxEvent, UseCaseError> {
    let actor = Actor::new(Uuid::nil(), workspace_id, Vec::new(), Channel::System);
    let changes = AuditChanges::new()
        .value("copy_of_who_left_erased", true)
        .value("deal_ids", json!(erased.deal_ids))
        .value("contact_document_ids", json!(erased.contact_document_ids));
    AuditEntry::new(&actor, AuditAction::Deleted, "contact", contact_id, changes)
        .into_event(workspace_id)
}

pub fn arrival_marked(
    actor: &Actor,
    contact_id: Uuid,
    step: ArrivalStep,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value(step.as_str(), true);
    AuditEntry::new(actor, AuditAction::Updated, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

pub fn deal_left_by(
    actor: &Actor,
    deal_id: Uuid,
    user_id: Uuid,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("removed_assignee_id", user_id.to_string());
    AuditEntry::new(actor, AuditAction::Updated, "deal", deal_id, changes)
        .into_event(actor.workspace_id())
}

/// The change that made an open request lose its sense says so in its own record.
pub fn with_cancelled_request(mut event: OutboxEvent) -> OutboxEvent {
    event.payload["changes"]["ownership_request"] = RequestStatus::Cancelled.as_str().into();
    event
}

/// The reason is a free text of one side, so it stays out.
pub fn ownership_request_event(
    actor: &Actor,
    step: RequestStep,
) -> Result<OutboxEvent, UseCaseError> {
    let mut changes = AuditChanges::new()
        .value("ownership_request", step.status.as_str())
        .value("requested_ownership", step.change.to.as_str())
        .value("broker_member_id", step.change.broker_member_id.to_string());
    if step.is_repeated {
        changes = changes.value("repeated_document", true);
    }
    let action = AuditAction::Updated;
    AuditEntry::new(actor, action, "contact", step.contact_id, changes)
        .into_event(actor.workspace_id())
}

pub fn ownership_reviewed(
    actor: &Actor,
    contact_id: Uuid,
    as_repeated: bool,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("ownership_reviewed_as_repeated", as_repeated);
    AuditEntry::new(actor, AuditAction::Updated, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

pub fn contact_merged(
    actor: &Actor,
    before: &Contact,
    after: &Contact,
    removed: &Contact,
    new_assignee: Option<Uuid>,
) -> Result<[OutboxEvent; 2], UseCaseError> {
    let mut kept =
        contact_changes(Some(before), after).value("merged_contact_id", removed.id().to_string());
    if let Some(member_id) = new_assignee {
        kept = kept.value("assignee_member_id", member_id.to_string());
    }
    let gone = AuditChanges::new().value("merged_into_id", after.id().to_string());
    let event = |action, id, changes| {
        AuditEntry::new(actor, action, "contact", id, changes).into_event(actor.workspace_id())
    };
    Ok([
        event(AuditAction::Updated, after.id(), kept)?,
        event(AuditAction::Deleted, removed.id(), gone)?,
    ])
}

/// Never the reasons: they may say who the person is.
pub fn erasure_request_event(
    actor: &Actor,
    step: &'static str,
    change: ErasureChange,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new()
        .value("erasure_request", step)
        .value("erasure_request_id", change.request_id.to_string())
        .value("erasure_target", change.target.as_str());
    let action = AuditAction::Updated;
    AuditEntry::new(actor, action, "contact", change.contact_id, changes)
        .into_event(actor.workspace_id())
}

pub fn erasure_items_confirmed(
    actor: &Actor,
    change: ErasureChange,
    items: &ShownToErase,
) -> Result<OutboxEvent, UseCaseError> {
    let mut event = erasure_request_event(actor, "items_confirmed", change)?;
    for (name, ids) in [
        ("property_ids", &items.property_ids),
        ("authorization_ids", &items.authorization_ids),
        ("rental_file_ids", &items.rental_file_ids),
    ] {
        if !ids.is_empty() {
            event.payload["changes"][name] = json!(ids);
        }
    }
    Ok(event)
}

pub fn erasure_document_opened(
    actor: &Actor,
    change: ErasureChange,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("erasure_request_id", change.request_id.to_string());
    let action = AuditAction::Revealed;
    AuditEntry::new(actor, action, "contact", change.contact_id, changes)
        .into_event(actor.workspace_id())
}

/// In the name of who asked, through the system: the request says when and why.
pub fn erasure_settled(settled: &SettledErasure) -> Result<OutboxEvent, UseCaseError> {
    let SettledErasure {
        workspace_id,
        asked_by,
        change,
        status,
        erased,
    } = settled;
    let actor = Actor::new(*asked_by, *workspace_id, Vec::new(), Channel::System);
    let is_applied = *status == ErasureStatus::Applied;
    let mut event = match (is_applied, change.target) {
        (true, ErasureTarget::Contact) => contact_anonymized(&actor, change.contact_id, erased)?,
        _ => return erasure_request_event(&actor, status.as_str(), *change),
    };
    let changes = &mut event.payload["changes"];
    changes["erasure_request"] = status.as_str().into();
    changes["erasure_request_id"] = change.request_id.to_string().into();
    changes["erasure_target"] = change.target.as_str().into();
    Ok(event)
}

pub fn contact_anonymized(
    actor: &Actor,
    contact_id: Uuid,
    erased: &Erased,
) -> Result<OutboxEvent, UseCaseError> {
    let ids = |ids: &[Uuid]| ids.iter().map(Uuid::to_string).collect::<Vec<_>>();
    let mut changes = AuditChanges::new()
        .value("anonymized", true)
        .value("deal_ids", ids(&erased.deal_ids))
        .value("contact_document_ids", ids(&erased.contact_document_ids));
    if !erased.property_ids.is_empty() {
        changes = changes.value("property_ids", ids(&erased.property_ids));
    }
    if !erased.authorization_ids.is_empty() {
        changes = changes.value("authorization_ids", ids(&erased.authorization_ids));
    }
    if !erased.rental_file_ids.is_empty() {
        changes = changes.value("rental_file_ids", ids(&erased.rental_file_ids));
    }
    if !erased.erasure_request_ids.is_empty() {
        let cancelled = ids(&erased.erasure_request_ids);
        changes = changes.value("cancelled_erasure_request_ids", cancelled);
    }
    AuditEntry::new(actor, AuditAction::Deleted, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

pub fn stage_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&Stage>,
    after: &Stage,
) -> Result<OutboxEvent, UseCaseError> {
    let mut changes = AuditChanges::new();
    if before.map(Stage::name) != Some(after.name()) {
        changes = changes.value("name", after.name());
    }
    if before.map(Stage::position) != Some(after.position()) {
        changes = changes.value("position", after.position());
    }
    let is_in_agency = actor.agency_member_id().is_some();
    if is_in_agency && before.map(Stage::simple) != Some(after.simple()) {
        changes = changes.value("simple_stage", after.simple().as_str());
    }
    if after.funnel() == FunnelKind::Rent {
        changes = changes.value("funnel", after.funnel().as_str());
    }
    AuditEntry::new(actor, action, "stage", after.id(), changes).into_event(actor.workspace_id())
}

pub fn lead_form_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&LeadForm>,
    after: &LeadForm,
) -> Result<OutboxEvent, UseCaseError> {
    let old = before.map(LeadForm::data);
    let new = after.data();
    let mut changes = AuditChanges::new();
    if old.map(|data| &data.name) != Some(&new.name) {
        changes = changes.value("name", new.name.as_str());
    }
    if old.map(|data| data.intent) != Some(new.intent) {
        changes = changes.value("intent", new.intent.as_str());
    }
    if old.map(|data| &data.sites) != Some(&new.sites) {
        let sites: Vec<&str> = new.sites.iter().map(SiteAddress::origin).collect();
        changes = changes.value("sites", sites);
    }
    if old.map(|data| data.is_active) != Some(new.is_active) {
        changes = changes.value("is_active", new.is_active);
    }
    if before.map(LeadForm::consent_version) != Some(after.consent_version()) {
        changes = changes.value("consent_version", after.consent_version());
    }
    if before.map(LeadForm::key) != Some(after.key()) {
        changes = changes.changed("key");
    }
    AuditEntry::new(actor, action, "lead_form", after.id(), changes)
        .into_event(actor.workspace_id())
}

pub fn duplicate_dismissed(actor: &Actor, deal_id: Uuid) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("possible_duplicate", false);
    AuditEntry::new(actor, AuditAction::Updated, "deal", deal_id, changes)
        .into_event(actor.workspace_id())
}

pub fn deal_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&Deal>,
    after: &Deal,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = deal_changes(before, after);
    AuditEntry::new(actor, action, "deal", after.id(), changes).into_event(actor.workspace_id())
}

/// The names the audit gives to what changed, so that there is one vocabulary to translate.
pub fn changed_contact_fields(before: &Contact, after: &Contact) -> Vec<String> {
    names(contact_changes(Some(before), after))
}

pub fn changed_deal_fields(before: &Deal, after: &Deal) -> Vec<String> {
    names(deal_changes(Some(before), after))
}

fn names(changes: AuditChanges) -> Vec<String> {
    match Value::from(changes) {
        Value::Object(changes) => changes.into_iter().map(|(field, _)| field).collect(),
        _ => Vec::new(),
    }
}

fn deal_changes(before: Option<&Deal>, after: &Deal) -> AuditChanges {
    let old = before.map(Deal::data);
    let new = after.data();
    let mut changes = AuditChanges::new();
    let parties = |parties: &[DealParty]| -> Value {
        parties
            .iter()
            .map(|party| json!({ "contact_id": party.contact_id, "role": party.role.as_str() }))
            .collect()
    };
    for (field, old, new) in [
        (
            "stage_id",
            old.map(|data| json!(data.stage_id)),
            json!(new.stage_id),
        ),
        (
            "value_cents",
            old.map(|data| json!(data.value_cents)),
            json!(new.value_cents),
        ),
        (
            "due_on",
            old.map(|data| json!(data.due_on.map(|date| date.to_string()))),
            json!(new.due_on.map(|date| date.to_string())),
        ),
        (
            "closed_on",
            before.map(|deal| json!(closed_on(deal))),
            json!(closed_on(after)),
        ),
        (
            "loss_reason",
            old.map(|data| json!(loss_reason(data))),
            json!(loss_reason(new)),
        ),
        (
            "property_id",
            old.map(|data| json!(data.property.id)),
            json!(new.property.id),
        ),
        (
            "development_id",
            old.map(|data| json!(data.property.development_id)),
            json!(new.property.development_id),
        ),
        (
            "floor_plan_id",
            old.map(|data| json!(data.property.floor_plan_id)),
            json!(new.property.floor_plan_id),
        ),
        (
            "property_use",
            old.map(|data| json!(data.property.property_use.map(PropertyUse::as_str))),
            json!(new.property.property_use.map(PropertyUse::as_str)),
        ),
        (
            "assignees",
            old.map(|data| json!(data.assignees)),
            json!(new.assignees),
        ),
        (
            "parties",
            old.map(|data| parties(&data.parties)),
            parties(&new.parties),
        ),
    ] {
        if old.unwrap_or(Value::Null) != new {
            changes = changes.value(field, new);
        }
    }
    for (field, old, new) in [
        (
            "property_title",
            old.map(|data| &data.property.title),
            &new.property.title,
        ),
        (
            "development",
            old.map(|data| &data.property.development),
            &new.property.development,
        ),
        (
            "floor_plan",
            old.map(|data| &data.property.floor_plan),
            &new.property.floor_plan,
        ),
        (
            "property_type",
            old.map(|data| &data.property.property_type),
            &new.property.property_type,
        ),
        (
            "description",
            old.map(|data| &data.description),
            &new.description,
        ),
        (
            "contract_url",
            old.map(|data| &data.contract_url),
            &new.contract_url,
        ),
    ] {
        if old.unwrap_or(&None) != new {
            changes = changes.changed(field);
        }
    }
    // Never which one: the audit stays when the customer of the deal is anonymized.
    if old.and_then(|data| data.property.unit_id) != new.property.unit_id {
        changes = changes.changed("unit");
    }
    if old.and_then(|data| data.fee) != new.fee {
        changes = changes.changed("fee");
    }
    changes
}

fn closed_on(deal: &Deal) -> Option<String> {
    deal.closing().map(|closing| closing.closed_on.to_string())
}

fn loss_reason(data: &DealData) -> Option<&'static str> {
    match data.ending {
        Some(DealEnding::Lost(reason)) => Some(reason.as_str()),
        _ => None,
    }
}

pub fn lead_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&Lead>,
    after: &Lead,
) -> Result<OutboxEvent, UseCaseError> {
    let old = before.map(Lead::data);
    let new = after.data();
    let mut changes = AuditChanges::new();
    if old.map(|data| data.intent) != Some(new.intent) {
        changes = changes.value("intent", new.intent.as_str());
    }
    if old.and_then(|data| data.source) != new.source {
        changes = changes.value("source", new.source.map(LeadSource::as_str));
    }
    for (field, changed) in [
        (
            "campaign",
            old.and_then(|data| data.campaign.as_ref()) != new.campaign.as_ref(),
        ),
        (
            "utm",
            old.map(|data| data.utm.clone()).unwrap_or_default() != new.utm,
        ),
        (
            "property_of_interest",
            old.and_then(|data| data.property_of_interest.as_ref())
                != new.property_of_interest.as_ref(),
        ),
        (
            "down_payment_cents",
            old.and_then(|data| data.down_payment_cents) != new.down_payment_cents,
        ),
        (
            "desired_installment_cents",
            old.and_then(|data| data.desired_installment_cents) != new.desired_installment_cents,
        ),
        (
            "message",
            old.and_then(|data| data.message.as_ref()) != new.message.as_ref(),
        ),
    ] {
        if changed {
            changes = changes.changed(field);
        }
    }
    AuditEntry::new(actor, action, "lead", after.id(), changes).into_event(actor.workspace_id())
}

pub fn activity_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&Activity>,
    after: &Activity,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = changed_fields(
        before.map(activity_fields),
        activity_fields(after),
        &["text"],
    );
    AuditEntry::new(actor, action, "activity", after.id(), changes).into_event(actor.workspace_id())
}

pub fn follow_up_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&FollowUp>,
    after: &FollowUp,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = changed_fields(
        before.map(follow_up_fields),
        follow_up_fields(after),
        &["action", "note"],
    );
    AuditEntry::new(actor, action, "follow_up", after.id(), changes)
        .into_event(actor.workspace_id())
}

type Fields = Vec<(&'static str, Value)>;

fn changed_fields(before: Option<Fields>, after: Fields, free_text: &[&str]) -> AuditChanges {
    let before = before.unwrap_or_default();
    after
        .into_iter()
        .filter(|(field, value)| {
            let old = before.iter().find(|(name, _)| name == field);
            old.map_or(&Value::Null, |(_, old)| old) != value
        })
        .fold(AuditChanges::new(), |changes, (field, value)| {
            if free_text.contains(&field) {
                changes.changed(field)
            } else {
                changes.value(field, value)
            }
        })
}

fn activity_fields(activity: &Activity) -> Fields {
    let data = activity.data();
    let ActivityContent::Record {
        target,
        kind,
        text,
        amount_cents,
        proposal,
    } = &data.content
    else {
        return Vec::new();
    };
    let target = match target {
        ActivityTarget::Contact(id) => ("contact_id", json!(id)),
        ActivityTarget::Deal(id) => ("deal_id", json!(id)),
    };
    vec![
        target,
        ("kind", json!(kind.as_str())),
        ("occurred_at", json!(data.occurred_at.format(&Rfc3339).ok())),
        ("amount_cents", json!(amount_cents)),
        ("text", json!(text)),
        (
            "made_by",
            json!(proposal.map(|proposal| proposal.made_by.as_str())),
        ),
        (
            "valid_until",
            json!(
                proposal
                    .and_then(|proposal| proposal.valid_until)
                    .map(|day| day.to_string())
            ),
        ),
        (
            "proposal_status",
            json!(proposal.map(|proposal| proposal.status.as_str())),
        ),
        (
            "answers_id",
            json!(proposal.and_then(|proposal| proposal.answers_id)),
        ),
    ]
}

fn follow_up_fields(follow_up: &FollowUp) -> Fields {
    let data = follow_up.data();
    vec![
        ("contact_id", json!(data.contact_id)),
        ("deal_id", json!(data.deal_id)),
        ("assignee_id", json!(data.assignee_id)),
        ("action", json!(data.action)),
        ("due_on", json!(data.due_on.to_string())),
        (
            "due_time",
            json!(data.due_time.map(|time| time.to_string())),
        ),
        (
            "visit",
            data.visit.as_ref().map_or(Value::Null, |_| json!(true)),
        ),
        ("property_id", json!(data.property_id())),
        (
            "note",
            json!(data.visit.as_ref().and_then(|visit| visit.note.as_ref())),
        ),
        (
            "completed",
            follow_up
                .completed_at()
                .map_or(Value::Null, |_| json!(true)),
        ),
    ]
}

pub fn contact_document_event(
    actor: &Actor,
    action: AuditAction,
    document: &ContactDocument,
) -> Result<OutboxEvent, UseCaseError> {
    let data = document.data();
    let mut changes = AuditChanges::new().value("kind", data.kind.as_str());
    for (field, id) in [("contact_id", data.contact_id), ("deal_id", data.deal_id)] {
        if let Some(id) = id {
            changes = changes.value(field, id.to_string());
        }
    }
    AuditEntry::new(actor, action, "contact_document", document.id(), changes)
        .into_event(actor.workspace_id())
}

pub fn label_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&Label>,
    after: &Label,
) -> Result<OutboxEvent, UseCaseError> {
    let mut changes = AuditChanges::new();
    if before.map(Label::name) != Some(after.name()) {
        changes = changes.changed("name");
    }
    if before.map(Label::color) != Some(after.color()) {
        changes = changes.value("color", after.color().as_str());
    }
    AuditEntry::new(actor, action, "label", after.id(), changes).into_event(actor.workspace_id())
}

pub fn contract_template_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&ContractTemplate>,
    after: &ContractTemplate,
) -> Result<OutboxEvent, UseCaseError> {
    let mut changes = AuditChanges::new().value("kind", after.kind().as_str());
    if before.map(ContractTemplate::name) != Some(after.name()) {
        changes = changes.changed("name");
    }
    if before.map(ContractTemplate::text) != Some(after.text()) {
        changes = changes.changed("text");
    }
    AuditEntry::new(actor, action, "contract_template", after.id(), changes)
        .into_event(actor.workspace_id())
}

pub fn labels_assigned(
    actor: &Actor,
    target: LabelTarget,
    added: &[Uuid],
    removed: &[Uuid],
) -> Result<OutboxEvent, UseCaseError> {
    let (entity, id) = match target {
        LabelTarget::Contact(id) => ("contact", id),
        LabelTarget::Deal(id) => ("deal", id),
    };
    let mut changes = AuditChanges::new();
    for (field, labels) in [("labels_added", added), ("labels_removed", removed)] {
        if !labels.is_empty() {
            let labels: Vec<String> = labels.iter().map(Uuid::to_string).collect();
            changes = changes.value(field, labels);
        }
    }
    AuditEntry::new(actor, AuditAction::Updated, entity, id, changes)
        .into_event(actor.workspace_id())
}

pub fn checklist_item_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&ChecklistItem>,
    after: &ChecklistItem,
    moved: bool,
) -> Result<OutboxEvent, UseCaseError> {
    let mut changes = AuditChanges::new().value("deal_id", after.deal_id().to_string());
    if before.map(ChecklistItem::text) != Some(after.text()) {
        changes = changes.changed("text");
    }
    if before.map(ChecklistItem::done) != Some(after.done()) {
        changes = changes.value("done", after.done());
    }
    if moved {
        changes = changes.changed("position");
    }
    AuditEntry::new(actor, action, "deal_checklist_item", after.id(), changes)
        .into_event(actor.workspace_id())
}

fn contact_changes(before: Option<&Contact>, after: &Contact) -> AuditChanges {
    let old = before.map(Contact::data);
    let new = after.data();
    let mut changes = AuditChanges::new();
    let differs = |same: fn(&ContactData, &ContactData) -> bool, filled: bool| match old {
        Some(old) => !same(old, new),
        None => filled,
    };

    if differs(|a, b| a.contact_type == b.contact_type, true) {
        changes = changes.value("contact_type", new.contact_type.as_str());
    }
    if differs(|a, b| a.whatsapp == b.whatsapp, true) {
        changes = changes.masked("whatsapp", new.whatsapp.as_e164());
    }
    if differs(|a, b| a.email == b.email, new.email.is_some()) {
        let email = new.email.as_ref().map_or("", |email| email.address());
        changes = changes.masked("email", email);
    }
    if differs(|a, b| a.document == b.document, new.document.is_some()) {
        let document = new
            .document
            .as_ref()
            .map_or("", |document| document.number());
        changes = changes.masked("document", document);
    }
    if differs(|a, b| a.profiles == b.profiles, !new.profiles.is_empty()) {
        let profiles: Vec<&str> = new
            .profiles
            .iter()
            .map(|profile| profile.as_str())
            .collect();
        changes = changes.value("profiles", profiles);
    }
    if differs(|a, b| a.source == b.source, new.source.is_some()) {
        changes = changes.value("source", new.source.map(|source| source.as_str()));
    }
    if differs(|a, b| a.legal_basis == b.legal_basis, true) {
        changes = changes.value("legal_basis", new.legal_basis.as_str());
    }
    if differs(|a, b| a.first_contact_on == b.first_contact_on, true) {
        changes = changes.value("first_contact_on", new.first_contact_on.to_string());
    }
    for (field, changed) in [
        ("name", differs(|a, b| a.name == b.name, true)),
        ("rg", differs(|a, b| a.rg == b.rg, new.rg.is_some())),
        (
            "rg_issuer",
            differs(|a, b| a.rg_issuer == b.rg_issuer, new.rg_issuer.is_some()),
        ),
        (
            "birth_date",
            differs(
                |a, b| a.birth_date == b.birth_date,
                new.birth_date.is_some(),
            ),
        ),
        (
            "marital_status",
            differs(
                |a, b| a.marital_status == b.marital_status,
                new.marital_status.is_some(),
            ),
        ),
        (
            "profession",
            differs(
                |a, b| a.profession == b.profession,
                new.profession.is_some(),
            ),
        ),
        (
            "address",
            differs(
                |a, b| a.address == b.address,
                new.address != Default::default(),
            ),
        ),
        (
            "notes",
            differs(|a, b| a.notes == b.notes, new.notes.is_some()),
        ),
        (
            "external_reference",
            differs(
                |a, b| a.external_reference == b.external_reference,
                new.external_reference.is_some(),
            ),
        ),
    ] {
        if changed {
            changes = changes.changed(field);
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::enterprise::value_objects::WhatsApp;
    use crate::test_support::{actor, full_contact_data};

    #[test]
    fn personal_values_never_appear_and_only_changed_fields_are_listed() {
        let now = clock::now();
        let workspace_id = Uuid::now_v7();
        let full = Contact::new(workspace_id, full_contact_data(), now).unwrap();

        let writer = actor(workspace_id, &[]);
        let event = contact_event(&writer, AuditAction::Created, None, &full).unwrap();

        assert_eq!(event.workspace_id, workspace_id);
        assert_eq!(event.payload["entity"], "contact");
        assert_eq!(event.payload["entity_id"], json!(full.id()));
        let created = &event.payload["changes"];
        let text = created.to_string();
        for secret in [
            "Ana",
            "62900000001",
            "ana@example.com",
            "52998224725",
            "1234567",
            "SSP",
            "1985",
            "married",
            "Arquiteta",
            "Rua das Flores",
            "Prefere manhã",
            "PLANILHA-7",
        ] {
            assert!(!text.contains(secret), "{secret}: {text}");
        }
        assert_eq!(created.as_object().unwrap().len(), 17);

        let bare = ContactData::named("Ana".into(), WhatsApp::parse("62900000001").unwrap(), now);
        let bare = Contact::new(workspace_id, bare, now).unwrap();
        let created = Value::from(contact_changes(None, &bare));
        let mut fields: Vec<&String> = created.as_object().unwrap().keys().collect();
        fields.sort();
        assert_eq!(
            fields,
            [
                "contact_type",
                "first_contact_on",
                "legal_basis",
                "name",
                "whatsapp"
            ]
        );

        let renamed = ContactData {
            name: "Bia".into(),
            email: None,
            ..full_contact_data()
        };
        let renamed = full.updated(renamed, now).unwrap();
        assert_eq!(
            Value::from(contact_changes(Some(&full), &renamed)),
            json!({ "name": { "changed": true }, "email": "" })
        );
    }
}
