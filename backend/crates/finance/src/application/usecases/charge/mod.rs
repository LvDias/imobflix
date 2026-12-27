pub mod end;
pub mod enter;
pub mod get;
pub mod list;
pub mod list_notices;
pub mod pay;
pub mod register;
pub mod send_notices;
pub mod set_active;
pub mod undo_payment;
pub mod update;

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::audit::{self, AuditField, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::{FinanceMember, FinanceMembers};
use crate::application::repositories::traits::{
    ChargeChange, ChargeRepository, EntryRepository, PaymentChange,
};
use crate::enterprise::entities::{
    BookRecord, BookRecordData, ChargeData, ChargeStatus, Entry, RecurringCharge,
};
use crate::enterprise::value_objects::{Amount, ChargeSchedule, EntryOrigin, PaymentMethod};

pub struct ChargeFields {
    pub name: String,
    pub payment_method: PaymentMethod,
    pub card_id: Option<Uuid>,
    pub amount: Amount,
    pub schedule: ChargeSchedule,
    pub category_id: Uuid,
    pub subcategory_id: Option<Uuid>,
    pub responsible_id: Uuid,
    pub notify: bool,
    pub paid_until: Option<Date>,
    /// None keeps what is saved.
    pub enters_on_due: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargeDetails {
    pub charge: RecurringCharge,
    pub category: String,
    pub subcategory: Option<String>,
    pub card: Option<String>,
    pub responsible: Option<FinanceMember>,
    pub status: ChargeStatus,
    pub next_due_date: Option<Date>,
    pub next_notice_date: Option<Date>,
    pub late_count: u32,
    pub late_total: i64,
    /// The dates of the expenses that entered by themselves and nobody paid.
    pub waiting: Vec<Date>,
}

struct Person {
    member: FinanceMember,
    book_ids: HashSet<Uuid>,
}

#[derive(Clone)]
pub struct ChargeDesk {
    book_access: BookAccess,
    members: Arc<dyn FinanceMembers>,
    entry_repository: Arc<dyn EntryRepository>,
    charge_repository: Arc<dyn ChargeRepository>,
}

impl ChargeDesk {
    pub fn new(
        book_access: BookAccess,
        members: Arc<dyn FinanceMembers>,
        entry_repository: Arc<dyn EntryRepository>,
        charge_repository: Arc<dyn ChargeRepository>,
    ) -> Self {
        Self {
            book_access,
            members,
            entry_repository,
            charge_repository,
        }
    }

    async fn people(&self, workspace_id: Uuid) -> Result<Vec<Person>, UseCaseError> {
        let mut people = Vec::new();
        for member in self.members.list(workspace_id).await? {
            let books = self
                .book_access
                .list_for_member(workspace_id, &member)
                .await?;
            people.push(Person {
                member,
                book_ids: books.iter().map(|book| book.id()).collect(),
            });
        }
        Ok(people)
    }

    async fn find(
        &self,
        actor: &Actor,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<RecurringCharge, UseCaseError> {
        self.book_access.open(actor, book_id).await?;
        self.charge_repository
            .find(actor.workspace_id(), book_id, id)
            .await?
            .ok_or(UseCaseError::NotFound("charge"))
    }

    async fn find_to_change(
        &self,
        actor: &Actor,
        book_id: Uuid,
        id: Uuid,
        version: i32,
    ) -> Result<RecurringCharge, UseCaseError> {
        let charge = self.find(actor, book_id, id).await?;
        if charge.version() != version {
            return Err(UseCaseError::Conflict("charge".into()));
        }
        ensure_not_ended(&charge)?;
        Ok(charge)
    }

    async fn checked(
        &self,
        actor: &Actor,
        book_id: Uuid,
        data: ChargeData,
    ) -> Result<ChargeData, UseCaseError> {
        let data = data.validated()?;
        let catalog = self
            .entry_repository
            .catalog(actor.workspace_id(), book_id)
            .await?;
        data.check_references(&catalog)?;
        let people = self.people(actor.workspace_id()).await?;
        let is_responsible = |person: &Person| {
            person.member.id == data.responsible_id && person.book_ids.contains(&book_id)
        };
        if !people.iter().any(is_responsible) {
            return Err(UseCaseError::validation(
                "responsible",
                "Escolha alguém que abre este livro.",
            ));
        }
        Ok(data)
    }

    async fn save(
        &self,
        actor: &Actor,
        before: RecurringCharge,
        after: RecurringCharge,
        payment: Option<(PaymentChange, EntryBatch)>,
    ) -> Result<(), UseCaseError> {
        let event = audit::updated(
            actor,
            FinanceEntity::RecurringCharge,
            before.id(),
            audit_fields(&before),
            audit_fields(&after),
        )?;
        let change = ChargeChange {
            before,
            after,
            payment,
            event: Some(event),
        };
        self.charge_repository.save(&change).await
    }

    async fn waiting(&self, charge: &RecurringCharge) -> Result<Vec<Entry>, UseCaseError> {
        if charge.data().enters_from.is_none() {
            return Ok(Vec::new());
        }
        self.charge_repository
            .waiting(charge.workspace_id(), charge.book_id(), &[charge.id()])
            .await
    }

    async fn details(
        &self,
        people: &[Person],
        book_id: Uuid,
        today: Date,
        charges: Vec<RecurringCharge>,
    ) -> Result<Vec<ChargeDetails>, UseCaseError> {
        let Some(workspace_id) = charges.first().map(RecurringCharge::workspace_id) else {
            return Ok(Vec::new());
        };
        let catalog = self.entry_repository.catalog(workspace_id, book_id).await?;
        let marked: Vec<Uuid> = charges
            .iter()
            .filter(|charge| charge.data().enters_from.is_some())
            .map(RecurringCharge::id)
            .collect();
        let waiting = if marked.is_empty() {
            Vec::new()
        } else {
            self.charge_repository
                .waiting(workspace_id, book_id, &marked)
                .await?
        };
        charges
            .into_iter()
            .map(|charge| {
                let data = charge.data();
                let is_open = data.ended_on.is_none();
                Ok(ChargeDetails {
                    category: name(catalog.category(data.category_id), |data| &data.name)?,
                    subcategory: data
                        .subcategory_id
                        .map(|id| name(catalog.subcategory(id), |data| &data.name))
                        .transpose()?,
                    card: data
                        .card_id
                        .map(|id| name(catalog.card(id), |data| &data.name))
                        .transpose()?,
                    responsible: responsible(people, &charge).cloned(),
                    status: data.status(today),
                    next_due_date: is_open.then(|| data.next_due_date()),
                    next_notice_date: is_open.then(|| data.next_notice_date()),
                    late_count: data.late_count(today),
                    late_total: data.late_total(today),
                    waiting: waiting
                        .iter()
                        .filter(|entry| entry.data().origin == EntryOrigin::Charge(charge.id()))
                        .map(|entry| entry.data().date)
                        .collect(),
                    charge,
                })
            })
            .collect()
    }

    async fn details_of(
        &self,
        today: Date,
        charge: RecurringCharge,
    ) -> Result<ChargeDetails, UseCaseError> {
        let people = self.people(charge.workspace_id()).await?;
        self.details(&people, charge.book_id(), today, vec![charge])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("charge"))
    }
}

fn responsible<'a>(people: &'a [Person], charge: &RecurringCharge) -> Option<&'a FinanceMember> {
    people
        .iter()
        .find(|person| {
            person.member.id == charge.data().responsible_id
                && person.book_ids.contains(&charge.book_id())
        })
        .map(|person| &person.member)
}

fn owner_of(people: &[Person]) -> Option<&Person> {
    people
        .iter()
        .find(|person| person.member.is_owner && !person.member.is_person_removed)
}

fn ensure_unpaired(waiting: &Entry) -> Result<(), UseCaseError> {
    if waiting.data().transfer_id.is_some() {
        return Err(UseCaseError::Refused(
            "O gasto que está em Aguardando está pareado com um lançamento de outro livro. \
             Desfaça o par primeiro."
                .into(),
        ));
    }
    Ok(())
}

/// The expenses that leave the book because nobody will pay them in this charge.
fn leaving(
    batch: EntryBatch,
    waiting: impl IntoIterator<Item = Entry>,
) -> Result<EntryBatch, UseCaseError> {
    waiting.into_iter().try_fold(batch, |batch, entry| {
        ensure_unpaired(&entry)?;
        Ok(batch.remove(entry))
    })
}

fn ensure_not_ended(charge: &RecurringCharge) -> Result<(), UseCaseError> {
    if charge.data().ended_on.is_some() {
        return Err(UseCaseError::Refused(
            "Esta cobrança foi encerrada e não pode ser reaberta.".into(),
        ));
    }
    Ok(())
}

fn name<D: BookRecordData>(
    record: Option<&BookRecord<D>>,
    name: fn(&D) -> &String,
) -> Result<String, UseCaseError> {
    record
        .map(|record| name(record.data()).clone())
        .ok_or_else(|| UseCaseError::Internal("charge reference without a record".into()))
}

fn audit_fields(charge: &RecurringCharge) -> Vec<AuditField> {
    let data = charge.data();
    let id = |id: Option<Uuid>| Value::from(id.map(|id| id.to_string()));
    let date = |date: Option<Date>| Value::from(date.map(|date| date.to_string()));
    vec![
        AuditField::shown("book_id", charge.book_id().to_string()),
        AuditField::private("name", data.name.as_str()),
        AuditField::shown("payment_method", data.payment_method.as_str()),
        AuditField::shown("card_id", id(data.card_id)),
        AuditField::shown("amount_cents", data.amount.cents()),
        AuditField::shown("frequency", data.schedule.frequency().as_str()),
        AuditField::shown("month", data.schedule.due_month()),
        AuditField::shown("due_day", data.schedule.due_day().get()),
        AuditField::shown("notice_day", data.schedule.notice_day().get()),
        AuditField::shown("category_id", data.category_id.to_string()),
        AuditField::shown("subcategory_id", id(data.subcategory_id)),
        AuditField::shown("responsible_id", data.responsible_id.to_string()),
        AuditField::shown("is_active", data.is_active),
        AuditField::shown("notify", data.notify),
        AuditField::shown("enters_on_due", data.enters_on_due.then_some(true)),
        AuditField::shown("paid_until", date(data.paid_until)),
        AuditField::shown("ended_on", date(data.ended_on)),
        AuditField::private("external_reference", data.external_reference.clone()),
    ]
}

#[cfg(test)]
mod scene;
