use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use time::macros::date;
use uuid::Uuid;

use super::pay::{PayChargeRequest, PayChargeUseCase};
use super::register::{RegisterChargeRequest, RegisterChargeUseCase};
use super::{ChargeDesk, ChargeDetails, ChargeFields};
use crate::application::book_access::{ACCESS_PERMISSION, BookAccess};
use crate::application::ports::{FinanceMember, InMemoryFinanceMembers};
use crate::application::repositories::fakes::{
    InMemoryBookRepository, InMemoryChargeRepository, InMemoryEntryRepository,
};
use crate::enterprise::entities::{Book, ChargeData, RecurringCharge};
use crate::enterprise::value_objects::BookKind;
use crate::test_support::{Catalog, actor, cents, charge_data, member, owner};

pub const TODAY: Date = date!(2026 - 01 - 15);

pub struct Scene {
    pub desk: ChargeDesk,
    pub books: Arc<InMemoryBookRepository>,
    pub members: Arc<InMemoryFinanceMembers>,
    pub entries: Arc<InMemoryEntryRepository>,
    pub charges: Arc<InMemoryChargeRepository>,
    pub catalog: Catalog,
    pub personal: Catalog,
    pub owner: Actor,
    pub titular: FinanceMember,
    pub company_member: Actor,
    pub member: FinanceMember,
}

impl Scene {
    pub fn new() -> Self {
        let owner = owner(Uuid::now_v7());
        let workspace_id = owner.workspace_id();
        let books = Arc::new(InMemoryBookRepository::default());
        let [catalog, personal] = [
            ("Empresa", BookKind::Business),
            ("Pessoal", BookKind::Personal),
        ]
        .map(|(name, kind)| {
            let book = Book::new(workspace_id, name, kind).unwrap();
            books.insert(book.clone());
            Catalog::for_book(workspace_id, book.id())
        });
        let company_member = actor(workspace_id, &[ACCESS_PERMISSION]);
        let person = member(company_member.user_id());
        books.grant(catalog.book.book_id, person.id);
        let titular = FinanceMember {
            is_owner: true,
            ..member(owner.user_id())
        };
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(workspace_id, vec![titular.clone(), person.clone()]);
        let entries = Arc::new(InMemoryEntryRepository::with([
            catalog.book.clone(),
            personal.book.clone(),
        ]));
        let charges = Arc::new(InMemoryChargeRepository::new(entries.clone()));
        Self {
            desk: ChargeDesk::new(
                BookAccess::new(books.clone(), members.clone()),
                members.clone(),
                entries.clone(),
                charges.clone(),
            ),
            books,
            members,
            entries,
            charges,
            catalog,
            personal,
            owner,
            titular,
            company_member,
            member: person,
        }
    }

    pub fn book_id(&self) -> Uuid {
        self.catalog.book.book_id
    }

    pub fn data(&self) -> ChargeData {
        ChargeData {
            responsible_id: self.member.id,
            ..charge_data(&self.catalog)
        }
    }

    pub fn personal_data(&self) -> ChargeData {
        ChargeData {
            responsible_id: self.titular.id,
            ..charge_data(&self.personal)
        }
    }

    pub fn store(&self, data: ChargeData) -> RecurringCharge {
        let book = if data.category_id == self.personal_data().category_id {
            &self.personal.book
        } else {
            &self.catalog.book
        };
        let charge = RecurringCharge::new(book.workspace_id, book.book_id, data).unwrap();
        self.charges.insert(charge.clone());
        charge
    }

    pub fn request(&self, data: ChargeData) -> RegisterChargeRequest {
        RegisterChargeRequest {
            book_id: self.book_id(),
            action_id: Uuid::now_v7(),
            today: TODAY,
            external_reference: data.external_reference.clone(),
            fields: fields(data),
        }
    }

    pub async fn register(&self, data: ChargeData) -> Result<ChargeDetails, UseCaseError> {
        RegisterChargeUseCase::new(self.desk.clone())
            .handle(&self.owner, self.request(data))
            .await
            .map(|response| response.data)
    }

    pub fn payment(&self, id: Uuid, due_date: Date) -> PayChargeRequest {
        PayChargeRequest {
            book_id: self.book_id(),
            id,
            due_date,
            date: TODAY,
            amount: cents(15_000),
            version: None,
            action_id: None,
            today: TODAY,
        }
    }

    pub async fn pay(&self, id: Uuid, due_date: Date) -> Result<ChargeDetails, UseCaseError> {
        PayChargeUseCase::new(self.desk.clone())
            .handle(&self.owner, self.payment(id, due_date))
            .await
            .map(|response| response.data)
    }

    pub fn visitors(&self) -> Vec<(Actor, u16)> {
        let workspace_id = self.owner.workspace_id();
        vec![
            (self.company_member.clone(), 200),
            (owner(Uuid::now_v7()), 404),
            (actor(workspace_id, &["finance:manage"]), 403),
        ]
    }
}

pub fn fields(data: ChargeData) -> ChargeFields {
    ChargeFields {
        name: data.name,
        payment_method: data.payment_method,
        card_id: data.card_id,
        amount: data.amount,
        schedule: data.schedule,
        category_id: data.category_id,
        subcategory_id: data.subcategory_id,
        responsible_id: data.responsible_id,
        notify: data.notify,
        paid_until: data.paid_until,
        enters_on_due: Some(data.enters_on_due),
    }
}

pub fn status<T>(result: Result<T, UseCaseError>) -> u16 {
    result.map_or_else(|error| error.status().as_u16(), |_| 200)
}

pub fn field<T>(result: Result<T, UseCaseError>) -> Option<String> {
    result.err().and_then(|error| error.body().error.field)
}
