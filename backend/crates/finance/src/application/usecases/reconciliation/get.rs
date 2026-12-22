use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use time::{Date, Month as CalendarMonth};
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::entry_details::EntryDetails;
use crate::application::repositories::traits::{
    EntryRepository, ReconciliationFilter, ReconciliationTotal, TransferRepository,
};
use crate::enterprise::entities::{Book, BookCatalog, Entry, Transfer};
use crate::enterprise::value_objects::{BookKind, Month};

pub struct GetReconciliationRequest {
    pub company_book_id: Uuid,
    pub personal_book_id: Uuid,
    pub year: i32,
    pub is_paired: bool,
    pub page: PageRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counterpart {
    pub book: Book,
    pub entry: EntryDetails,
    pub transfer_id: Uuid,
    pub transfer_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciledEntry {
    pub entry: EntryDetails,
    pub counterpart: Option<Counterpart>,
    pub suggestions: Vec<EntryDetails>,
}

pub struct GetReconciliationResponse {
    pub data: Vec<ReconciledEntry>,
    pub meta: PageMeta,
    pub totals: Vec<ReconciliationTotal>,
}

pub struct GetReconciliationUseCase {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    transfer_repository: Arc<dyn TransferRepository>,
}

impl GetReconciliationUseCase {
    pub fn new(
        book_access: BookAccess,
        entry_repository: Arc<dyn EntryRepository>,
        transfer_repository: Arc<dyn TransferRepository>,
    ) -> Self {
        Self {
            book_access,
            entry_repository,
            transfer_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetReconciliationRequest,
    ) -> Result<GetReconciliationResponse, UseCaseError> {
        let workspace_id = actor.workspace_id();
        let company = self.book_access.open(actor, request.company_book_id);
        let company = company.await?;
        let personal = self.book_access.open(actor, request.personal_book_id);
        let personal = personal.await?;
        ensure_kind(&company, BookKind::Business, "company_book")?;
        ensure_kind(&personal, BookKind::Personal, "personal_book")?;
        let (first_day, last_day) = days_of(request.year)?;
        let filter = ReconciliationFilter {
            book_id: company.id(),
            first_day,
            last_day,
            is_paired: request.is_paired,
        };
        let page = self
            .transfer_repository
            .reconciliation(workspace_id, &filter, request.page)
            .await?;
        let counted = page
            .totals
            .iter()
            .filter(|total| total.is_paired == request.is_paired);
        let meta = request.page.meta(counted.map(|total| total.count).sum());

        let transfers = self.transfers(workspace_id, &page.entries).await?;
        let suggestions = if request.is_paired {
            Vec::new()
        } else {
            let ids: Vec<Uuid> = page.entries.iter().map(Entry::id).collect();
            self.transfer_repository
                .suggestions(workspace_id, personal.id(), &ids)
                .await?
        };
        let books = self.book_access.list(actor).await?;
        let mut catalogs = Catalogs {
            entry_repository: self.entry_repository.clone(),
            workspace_id,
            known: HashMap::new(),
        };
        let mut data = Vec::new();
        for entry in page.entries {
            let transfer = entry
                .data()
                .transfer_id
                .and_then(|id| transfers.iter().find(|transfer| transfer.id() == id));
            let has_hidden_side = transfer.is_some_and(|transfer| {
                transfer
                    .entries()
                    .any(|side| !books.iter().any(|book| book.id() == side.book_id()))
            });
            let mut counterpart = None;
            if let Some(transfer) = transfer
                && let Some(other) = transfer
                    .entries()
                    .find(|side| side.book_id() != company.id())
                && let Some(book) = books.iter().find(|book| book.id() == other.book_id())
            {
                counterpart = Some(Counterpart {
                    book: book.clone(),
                    entry: catalogs.details(other.clone(), false).await?,
                    transfer_id: transfer.id(),
                    transfer_version: transfer.version(),
                });
            }
            let mut suggested = Vec::new();
            for (_, other) in suggestions.iter().filter(|(id, _)| *id == entry.id()) {
                suggested.push(catalogs.details(other.clone(), false).await?);
            }
            data.push(ReconciledEntry {
                entry: catalogs.details(entry, has_hidden_side).await?,
                counterpart,
                suggestions: suggested,
            });
        }
        Ok(GetReconciliationResponse {
            data,
            meta,
            totals: page.totals,
        })
    }

    async fn transfers(
        &self,
        workspace_id: Uuid,
        entries: &[Entry],
    ) -> Result<Vec<Transfer>, UseCaseError> {
        let ids: Vec<Uuid> = entries
            .iter()
            .filter_map(|entry| entry.data().transfer_id)
            .collect();
        let mut sides: HashMap<Uuid, Vec<Entry>> = HashMap::new();
        for entry in self
            .transfer_repository
            .entries_of(workspace_id, &ids)
            .await?
        {
            if let Some(id) = entry.data().transfer_id {
                sides.entry(id).or_default().push(entry);
            }
        }
        sides
            .into_iter()
            .map(|(id, entries)| Transfer::restore(id, entries))
            .collect()
    }
}

struct Catalogs {
    entry_repository: Arc<dyn EntryRepository>,
    workspace_id: Uuid,
    known: HashMap<Uuid, BookCatalog>,
}

impl Catalogs {
    async fn details(
        &mut self,
        entry: Entry,
        has_hidden_side: bool,
    ) -> Result<EntryDetails, UseCaseError> {
        let book_id = entry.book_id();
        if !self.known.contains_key(&book_id) {
            let catalog = self.entry_repository.catalog(self.workspace_id, book_id);
            self.known.insert(book_id, catalog.await?);
        }
        let catalog = self
            .known
            .get(&book_id)
            .ok_or(UseCaseError::NotFound("book"))?;
        EntryDetails::new(catalog, entry, has_hidden_side)
    }
}

fn ensure_kind(book: &Book, kind: BookKind, field: &str) -> Result<(), UseCaseError> {
    if book.kind() == kind {
        return Ok(());
    }
    let message = match kind {
        BookKind::Business => "Escolha um livro da empresa.",
        BookKind::Personal => "Escolha um livro pessoal.",
    };
    Err(UseCaseError::validation(field, message))
}

fn days_of(year: i32) -> Result<(Date, Date), UseCaseError> {
    let invalid = || UseCaseError::validation("year", "Informe um ano válido.");
    if !Month::YEARS.contains(&year) {
        return Err(invalid());
    }
    let day = |month, day| Date::from_calendar_date(year, month, day).map_err(|_| invalid());
    Ok((
        day(CalendarMonth::January, 1)?,
        day(CalendarMonth::December, 31)?,
    ))
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::transfer::scene::{Scene, field, side, status};
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::{EntryGroup, EntryStatus};
    use crate::test_support::cents;

    fn use_case(scene: &Scene) -> GetReconciliationUseCase {
        GetReconciliationUseCase::new(
            scene.access.clone(),
            scene.entries.clone(),
            scene.transfers.clone(),
        )
    }

    fn request(scene: &Scene, is_paired: bool) -> GetReconciliationRequest {
        GetReconciliationRequest {
            company_book_id: scene.company.book.book_id,
            personal_book_id: scene.personal.book.book_id,
            year: 2026,
            is_paired,
            page: PageRequest::default(),
        }
    }

    #[tokio::test]
    async fn suggests_what_a_transfer_accepts_nearest_first_up_to_5_days() {
        let scene = Scene::new();
        let data = scene.company.entry(EntryGroup::Withdrawal);
        let sent = scene.store(&scene.company, data).await;
        let mut expected = Vec::new();
        for (day, position) in [
            (date!(2026 - 01 - 09), None),
            (date!(2026 - 01 - 10), Some(3)),
            (date!(2026 - 01 - 15), Some(0)),
            (date!(2026 - 01 - 16), Some(1)),
            (date!(2026 - 01 - 20), Some(4)),
            (date!(2026 - 01 - 13), Some(2)),
            (date!(2026 - 01 - 21), None),
        ] {
            let data = EntryData {
                date: day,
                ..scene.personal.entry(EntryGroup::Income)
            };
            let id = scene.store(&scene.personal, data).await.id();
            expected.extend(position.map(|position| (position, id)));
        }
        expected.sort_unstable();
        for data in EntryGroup::ALL
            .iter()
            .filter(|group| !Transfer::RECEIVER_GROUPS.contains(group))
            .map(|group| scene.personal.entry(*group))
            .chain([
                EntryData {
                    amount: cents(9_999),
                    ..scene.personal.entry(EntryGroup::Income)
                },
                EntryData {
                    status: EntryStatus::Cancelled,
                    ..scene.personal.entry(EntryGroup::Income)
                },
            ])
        {
            scene.store(&scene.personal, data).await;
        }
        let response = use_case(&scene)
            .handle(&scene.owner, request(&scene, false))
            .await
            .unwrap();
        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].entry.entry, sent);
        let suggested: Vec<Uuid> = response.data[0]
            .suggestions
            .iter()
            .map(|details| details.entry.id())
            .collect();
        let expected: Vec<Uuid> = expected.into_iter().map(|(_, id)| id).collect();
        assert_eq!(suggested, expected);
    }

    #[tokio::test]
    async fn a_pair_in_a_closed_book_counts_and_shows_nothing_of_it() {
        let scene = Scene::new();
        let sender = side(&scene.company, EntryGroup::Withdrawal);
        let receiver = side(&scene.hidden, EntryGroup::Income);
        scene.register(sender, receiver).await.unwrap();
        let use_case = use_case(&scene);
        for (person, is_hidden) in [(&scene.both_member, true), (&scene.owner, false)] {
            let request = request(&scene, true);
            let response = use_case.handle(person, request).await.unwrap();
            assert_eq!(response.meta.total, 1);
            let item = &response.data[0];
            assert_eq!(item.entry.has_hidden_side, is_hidden);
            assert_eq!(item.counterpart.is_none(), is_hidden);
            let data = item.entry.entry.data();
            assert_eq!(data.description != "Retirada para Pessoal", is_hidden);
            assert_eq!(data.transfer_id.is_none(), is_hidden);
        }
    }

    #[tokio::test]
    async fn needs_both_books_each_of_its_kind_and_a_valid_year() {
        let scene = Scene::new();
        let use_case = use_case(&scene);
        for person in [&scene.company_member, &scene.outsider] {
            let refused = use_case.handle(person, request(&scene, false)).await;
            assert_eq!(status(refused), 404);
        }
        let [company, personal] = [scene.company.book.book_id, scene.personal.book.book_id];
        for (expected, company_book_id, personal_book_id, year) in [
            ("company_book", personal, personal, 2026),
            ("personal_book", company, company, 2026),
            ("year", company, personal, 1899),
            ("year", company, personal, 2200),
        ] {
            let request = GetReconciliationRequest {
                company_book_id,
                personal_book_id,
                year,
                ..request(&scene, false)
            };
            let refused = use_case.handle(&scene.owner, request).await;
            assert_eq!(field(refused).as_deref(), Some(expected));
        }
    }
}
