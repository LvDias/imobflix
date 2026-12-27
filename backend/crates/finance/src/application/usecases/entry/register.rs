use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EntryDesk, EntryDetails, EntryFields};
use crate::application::action::Action;
use crate::application::entry_batch::{CardInstallments, EntryBatch};
use crate::application::usecases::invoice::calendar_of;
use crate::enterprise::entities::{BookCatalog, Entry, EntryData, InstallmentPart};
use crate::enterprise::value_objects::EntryOrigin;

pub struct RegisterEntryRequest {
    pub book_id: Uuid,
    pub action_id: Uuid,
    pub fields: EntryFields,
    pub external_reference: Option<String>,
    pub installments: Option<u16>,
}

pub struct RegisterEntryResponse {
    pub data: Vec<EntryDetails>,
}

pub struct RegisterEntryUseCase {
    desk: EntryDesk,
}

impl RegisterEntryUseCase {
    pub fn new(desk: EntryDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterEntryRequest,
    ) -> Result<RegisterEntryResponse, UseCaseError> {
        actor.require_change()?;
        let (workspace_id, book_id) = (actor.workspace_id(), request.book_id);
        self.desk.book_access.open(actor, book_id).await?;
        let action = Action::new(actor, "entry.register", request.action_id);
        let registered = self.desk.entry_list_repository.registered_by(&action);
        let repository = &self.desk.entry_repository;
        let ids = match registered.await? {
            Some(ids) => ids,
            None => {
                let catalog = repository.catalog(workspace_id, book_id).await?;
                let entries = Self::entries(&catalog, request)?;
                let installments = self.card_installments(&catalog, &entries).await?;
                let batch = EntryBatch::new(actor).create(entries).bill(installments);
                repository.create(&batch, &action).await?
            }
        };
        let created = repository.find(workspace_id, book_id, &ids).await?;
        if created.len() != ids.len() {
            return Err(UseCaseError::NotFound("entry"));
        }
        Ok(RegisterEntryResponse {
            data: self.desk.details(actor, book_id, created).await?,
        })
    }

    fn entries(
        catalog: &BookCatalog,
        request: RegisterEntryRequest,
    ) -> Result<Vec<Entry>, UseCaseError> {
        let fields = request.fields;
        let data = EntryData {
            date: fields.date,
            description: fields.description,
            category_id: fields.category_id,
            subcategory_id: fields.subcategory_id,
            payment_method: fields.payment_method,
            account_id: fields.account_id,
            card_id: fields.card_id,
            amount: fields.amount,
            status: fields.status,
            frequency: fields.frequency,
            note: fields.note,
            external_reference: request.external_reference,
            origin: EntryOrigin::Manual,
            transfer_id: None,
            invoice_payment_id: None,
        };
        match request.installments {
            None => Ok(vec![Entry::new(catalog, data)?]),
            Some(count) => {
                if !(2..=InstallmentPart::MAX).contains(&count) {
                    return Err(UseCaseError::validation(
                        "installments",
                        "Informe de 2 a 120 parcelas.",
                    ));
                }
                let parts = InstallmentPart::split(data.date, data.amount, count)?;
                Entry::installments(catalog, data, &parts)
            }
        }
    }

    async fn card_installments(
        &self,
        catalog: &BookCatalog,
        entries: &[Entry],
    ) -> Result<Option<CardInstallments>, UseCaseError> {
        let first = entries
            .first()
            .filter(|entry| entry.installment().is_some());
        let card = first
            .and_then(|entry| entry.data().card_id)
            .and_then(|id| catalog.card(id));
        let Some(card) = card else {
            return Ok(None);
        };
        let previous = self
            .desk
            .invoice_repository
            .previous_days(catalog.workspace_id, catalog.book_id)
            .await?;
        let dates = entries.iter().map(|entry| entry.data().date);
        let days = calendar_of(card, &previous).installment_days(dates);
        Ok(Some(CardInstallments {
            card: card.clone(),
            billed_on: entries.iter().map(Entry::id).zip(days).collect(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::entry::scene::{Scene, field, status};
    use crate::enterprise::entities::{BillingDays, BookRecord, PreviousBillingDays};
    use crate::enterprise::value_objects::{BillingDay, EntryGroup, EntryStatus};
    use crate::test_support::{card, cents, owner};

    #[tokio::test]
    async fn an_entry_takes_its_group_from_the_category_and_is_recorded() {
        let scene = Scene::new();
        for group in EntryGroup::ALL {
            let data = EntryData {
                external_reference: Some("linha 3".into()),
                ..scene.company.entry(*group)
            };
            let created = scene.register(data.clone(), None).await.unwrap();
            assert_eq!(created.len(), 1);
            assert_eq!(created[0].entry.group(), *group);
            assert!(*created[0].entry.data() == data);
            assert_eq!(created[0].entry.installment(), None);
        }
        assert_eq!(scene.entries.events().len(), EntryGroup::ALL.len());
    }

    #[tokio::test]
    async fn a_split_creates_every_part_at_once_from_2_to_120() {
        let scene = Scene::new();
        let data = EntryData {
            date: date!(2025 - 10 - 31),
            amount: cents(100_000),
            status: EntryStatus::Settled,
            ..scene.company.entry(EntryGroup::Income)
        };
        let created = scene.register(data.clone(), Some(3)).await.unwrap();
        let summary: Vec<_> = created
            .iter()
            .map(|details| {
                let data = details.entry.data();
                (
                    data.description.as_str(),
                    data.date,
                    data.amount.cents(),
                    data.status,
                )
            })
            .collect();
        let (settled, pending) = (EntryStatus::Settled, EntryStatus::Pending);
        assert_eq!(
            summary,
            [
                ("Lançamento (1/3)", date!(2025 - 10 - 31), 33_334, settled),
                ("Lançamento (2/3)", date!(2025 - 11 - 30), 33_333, pending),
                ("Lançamento (3/3)", date!(2025 - 12 - 31), 33_333, pending),
            ]
        );
        assert_eq!(scene.entries.events().len(), 3);

        let all = scene.register(data.clone(), Some(120)).await.unwrap();
        assert_eq!(all.len(), 120);
        for count in [0, 1, 121, u16::MAX] {
            let refused = scene.register(data.clone(), Some(count)).await;
            assert_eq!(field(refused).as_deref(), Some("installments"), "{count}");
        }
        let cheap = EntryData {
            amount: cents(2),
            ..data
        };
        let refused = scene.register(cheap, Some(3)).await;
        assert_eq!(field(refused).as_deref(), Some("installments"));
        assert_eq!(scene.entries.entries().len(), 123);
    }

    #[tokio::test]
    async fn on_a_card_nothing_starts_settled() {
        let scene = Scene::new();
        let card = EntryData {
            status: EntryStatus::Settled,
            ..scene.company.card_entry()
        };
        let refused = scene.register(card.clone(), None).await;
        assert_eq!(field(refused).as_deref(), Some("status"));
        let created = scene.register(card, Some(2)).await.unwrap();
        assert!(
            created
                .iter()
                .all(|details| details.entry.data().status == EntryStatus::Pending)
        );
    }

    #[tokio::test]
    async fn card_installments_take_one_invoice_each_without_skipping_any() {
        let day = |field, day| BillingDay::new(field, day).unwrap();
        let until_february_14 = PreviousBillingDays {
            valid_until: date!(2027 - 02 - 14),
            days: BillingDays {
                closing: day("closing_day", 1),
                due: day("due_day", 10),
            },
        };
        for (closing, previous, bought, dates, invoices) in [
            (
                28,
                None,
                date!(2027 - 01 - 30),
                vec![
                    date!(2027 - 01 - 30),
                    date!(2027 - 02 - 28),
                    date!(2027 - 03 - 30),
                ],
                vec![
                    date!(2027 - 02 - 28),
                    date!(2027 - 03 - 28),
                    date!(2027 - 04 - 28),
                ],
            ),
            (
                30,
                None,
                date!(2027 - 01 - 31),
                vec![
                    date!(2027 - 01 - 31),
                    date!(2027 - 02 - 28),
                    date!(2027 - 03 - 31),
                    date!(2027 - 04 - 30),
                ],
                vec![
                    date!(2027 - 02 - 28),
                    date!(2027 - 03 - 30),
                    date!(2027 - 04 - 30),
                    date!(2027 - 05 - 30),
                ],
            ),
            (
                16,
                Some(until_february_14),
                date!(2027 - 01 - 01),
                vec![
                    date!(2027 - 01 - 01),
                    date!(2027 - 02 - 01),
                    date!(2027 - 03 - 01),
                ],
                vec![
                    date!(2027 - 01 - 01),
                    date!(2027 - 02 - 01),
                    date!(2027 - 02 - 16),
                ],
            ),
        ] {
            let scene = Scene::new();
            let mut book = scene.company.book.clone();
            let days = card("Cartão", 1_000_000, closing, 10);
            let card = BookRecord::restore(
                scene.company.card,
                book.workspace_id,
                book.book_id,
                days,
                1,
                false,
            );
            book.cards = vec![card.clone()];
            scene.entries.set_catalog(book);
            let previous: Vec<_> = previous.map(|days| (card.id(), days)).into_iter().collect();
            scene.invoices.set_previous_days(previous.clone());
            let data = EntryData {
                date: bought,
                ..scene.company.card_entry()
            };
            let count = u16::try_from(dates.len()).unwrap();
            let created = scene.register(data, Some(count)).await.unwrap();
            let calendar = calendar_of(&card, &previous);
            let closings: Vec<_> = created
                .iter()
                .map(|part| calendar.invoice_of(scene.entries.billed_on(&part.entry)))
                .map(|invoice| invoice.closing_on)
                .collect();
            assert_eq!(closings, invoices);
            let kept: Vec<_> = created.iter().map(|part| part.entry.data().date).collect();
            assert_eq!(kept, dates);
        }
    }

    #[tokio::test]
    async fn a_repeated_action_returns_the_same_entries_only_through_their_book() {
        let scene = Scene::new();
        let use_case = RegisterEntryUseCase::new(scene.desk.clone());
        let action_id = Uuid::now_v7();
        let request = || RegisterEntryRequest {
            action_id,
            ..scene.request(scene.company.entry(EntryGroup::Income), Some(2))
        };
        let first = use_case.handle(&scene.owner, request()).await.unwrap();
        let again = use_case.handle(&scene.owner, request()).await.unwrap();
        assert_eq!(first.data, again.data);
        assert_eq!(scene.entries.entries().len(), 2);

        let elsewhere = RegisterEntryRequest {
            book_id: scene.personal.book.book_id,
            ..scene.request(scene.personal.entry(EntryGroup::Income), None)
        };
        let elsewhere = RegisterEntryRequest {
            action_id,
            ..elsewhere
        };
        let refused = use_case.handle(&scene.owner, elsewhere).await;
        assert_eq!(status(refused), 404);
        assert_eq!(scene.entries.entries().len(), 2);
    }

    #[tokio::test]
    async fn what_belongs_to_another_book_is_refused_and_a_closed_book_does_not_exist() {
        let scene = Scene::new();
        let foreign = scene.personal.entry(EntryGroup::Income);
        let refused = scene.register(foreign.clone(), None).await;
        assert_eq!(field(refused).as_deref(), Some("category"));

        let use_case = RegisterEntryUseCase::new(scene.desk.clone());
        for person in [&scene.company_member, &owner(Uuid::now_v7())] {
            let request = RegisterEntryRequest {
                book_id: scene.personal.book.book_id,
                ..scene.request(foreign.clone(), None)
            };
            assert_eq!(status(use_case.handle(person, request).await), 404);
        }
        assert!(scene.entries.entries().is_empty());
    }
}
