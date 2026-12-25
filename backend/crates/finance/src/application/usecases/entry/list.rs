use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{EntryDesk, EntryDetails};
use crate::application::repositories::traits::{EntryFilter, EntrySearch};
use crate::enterprise::value_objects::{EntryGroup, EntryStatus, Month, PaymentMethod, text};

pub struct ListEntriesRequest {
    pub book_id: Uuid,
    pub page: PageRequest,
    pub year: Option<i32>,
    pub month: Option<u8>,
    pub groups: Vec<EntryGroup>,
    pub statuses: Vec<EntryStatus>,
    pub category_id: Option<Uuid>,
    pub subcategory_id: Option<Uuid>,
    pub payment_method: Option<PaymentMethod>,
    pub account_id: Option<Uuid>,
    pub card_id: Option<Uuid>,
    pub commission_id: Option<Uuid>,
    pub awaited_in: Option<Uuid>,
    pub text: Option<String>,
}

#[derive(Debug)]
pub struct ListEntriesResponse {
    pub data: Vec<EntryDetails>,
    pub meta: PageMeta,
    pub counted_totals: Vec<(EntryGroup, i64)>,
}

pub struct ListEntriesUseCase {
    desk: EntryDesk,
}

impl ListEntriesUseCase {
    pub fn new(desk: EntryDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListEntriesRequest,
    ) -> Result<ListEntriesResponse, UseCaseError> {
        self.desk.book_access.open(actor, request.book_id).await?;
        let (first_day, last_day) = period(request.year, request.month)?;
        let text = text::optional("text", request.text.as_deref(), text::DESCRIPTION_MAX)?;
        let search = match text {
            Some(text) => Some(EntrySearch {
                text,
                visible_books: self
                    .desk
                    .book_access
                    .transfer_sides(actor, request.book_id)
                    .await?,
            }),
            None => None,
        };
        let filter = EntryFilter {
            first_day,
            last_day,
            groups: request.groups,
            statuses: request.statuses,
            category_id: request.category_id,
            subcategory_id: request.subcategory_id,
            payment_method: request.payment_method,
            account_id: request.account_id,
            card_id: request.card_id,
            commission_id: request.commission_id,
            awaited_in: request.awaited_in,
            search,
        };
        let found = self
            .desk
            .entry_list_repository
            .list(actor.workspace_id(), request.book_id, &filter, request.page)
            .await?;
        Ok(ListEntriesResponse {
            data: self
                .desk
                .details(actor, request.book_id, found.entries)
                .await?,
            meta: request.page.meta(found.total),
            counted_totals: found.counted_totals,
        })
    }
}

fn period(year: Option<i32>, month: Option<u8>) -> Result<(Date, Date), UseCaseError> {
    let (first, last) = match (year, month) {
        (Some(year), Some(month)) => {
            let month = Month::new(year, month)?;
            (month, month)
        }
        (Some(year), None) => (Month::new(year, 1)?, Month::new(year, 12)?),
        (None, None) => (
            Month::new(*Month::YEARS.start(), 1)?,
            Month::new(*Month::YEARS.end(), 12)?,
        ),
        (None, Some(_)) => {
            return Err(UseCaseError::validation("year", "Informe o ano do mês."));
        }
    };
    Ok((first.first_day(), last.last_day()))
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::entry::scene::{Scene, field, status};
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::EntryOrigin;
    use crate::test_support::{cents, owner};

    fn everything(book_id: Uuid) -> ListEntriesRequest {
        ListEntriesRequest {
            book_id,
            page: PageRequest::default(),
            year: None,
            month: None,
            groups: vec![],
            statuses: vec![],
            category_id: None,
            subcategory_id: None,
            payment_method: None,
            account_id: None,
            card_id: None,
            commission_id: None,
            awaited_in: None,
            text: None,
        }
    }

    async fn list(
        scene: &Scene,
        actor: &Actor,
        request: ListEntriesRequest,
    ) -> Result<ListEntriesResponse, UseCaseError> {
        ListEntriesUseCase::new(scene.desk.clone())
            .handle(actor, request)
            .await
    }

    #[tokio::test]
    async fn totals_cover_the_whole_filter_and_leave_out_only_what_is_cancelled() {
        let scene = Scene::new();
        for (group, amount, status) in [
            (EntryGroup::Redemption, 700, EntryStatus::Settled),
            (EntryGroup::Expense, 100, EntryStatus::Settled),
            (EntryGroup::Expense, 20, EntryStatus::Pending),
            (EntryGroup::Expense, 3, EntryStatus::Cancelled),
        ] {
            let data = EntryData {
                amount: cents(amount),
                status,
                ..scene.company.entry(group)
            };
            scene.store(&scene.company, data).await;
        }
        let request = ListEntriesRequest {
            page: PageRequest::new(Some(2), Some(3)).unwrap(),
            ..everything(scene.book_id())
        };
        let found = list(&scene, &scene.owner, request).await.unwrap();
        assert_eq!((found.data.len(), found.meta.total), (1, 4));
        let total = |group| {
            let mut totals = found.counted_totals.iter();
            totals.find(|(found, _)| *found == group).unwrap().1
        };
        assert_eq!(total(EntryGroup::Redemption), 700);
        assert_eq!(total(EntryGroup::Expense), 120);
    }

    #[tokio::test]
    async fn the_period_is_a_month_a_year_or_every_date() {
        let scene = Scene::new();
        for date in [
            date!(2025 - 12 - 31),
            date!(2026 - 01 - 01),
            date!(2026 - 01 - 31),
            date!(2026 - 12 - 31),
        ] {
            let data = EntryData {
                date,
                ..scene.company.entry(EntryGroup::Income)
            };
            scene.store(&scene.company, data).await;
        }
        for (year, month, expected) in [
            (Some(2026), Some(1), 2),
            (Some(2026), None, 3),
            (Some(2024), None, 0),
            (None, None, 4),
        ] {
            let request = ListEntriesRequest {
                year,
                month,
                ..everything(scene.book_id())
            };
            let found = list(&scene, &scene.owner, request).await.unwrap();
            assert_eq!(found.meta.total, expected, "{year:?} {month:?}");
        }
        for (year, month, expected) in [
            (None, Some(1), "year"),
            (Some(1800), None, "year"),
            (Some(2026), Some(13), "month"),
        ] {
            let request = ListEntriesRequest {
                year,
                month,
                ..everything(scene.book_id())
            };
            let refused = list(&scene, &scene.owner, request).await;
            assert_eq!(field(refused).as_deref(), Some(expected));
        }
        let request = ListEntriesRequest {
            text: Some("a".repeat(201)),
            ..everything(scene.book_id())
        };
        let refused = list(&scene, &scene.owner, request).await;
        assert_eq!(field(refused).as_deref(), Some("text"));
    }

    #[tokio::test]
    async fn a_search_does_not_reveal_the_text_of_a_transfer_with_a_book_the_person_cannot_open() {
        let scene = Scene::new();
        let sent = scene.transfer().await;
        for (person, text, expected) in [
            (&scene.owner, Some("pessoal"), 1),
            (&scene.company_member, Some("pessoal"), 0),
            (&scene.company_member, None, 1),
        ] {
            let request = ListEntriesRequest {
                text: text.map(Into::into),
                ..everything(scene.book_id())
            };
            let found = list(&scene, person, request).await.unwrap();
            assert_eq!(found.meta.total, expected);
            for details in found.data {
                let hidden = person.user_id() == scene.company_member.user_id();
                assert_eq!(details.has_hidden_side, hidden);
                assert_eq!(details.entry.data() == sent.data(), !hidden);
            }
        }
    }

    #[tokio::test]
    async fn the_entries_of_one_commission_are_found_without_a_period() {
        let scene = Scene::new();
        let commission_id = Uuid::now_v7();
        for origin in [
            EntryOrigin::Commission(commission_id),
            EntryOrigin::Commission(Uuid::now_v7()),
            EntryOrigin::Manual,
        ] {
            let data = EntryData {
                origin,
                ..scene.company.entry(EntryGroup::Income)
            };
            scene.store(&scene.company, data).await;
        }
        let request = ListEntriesRequest {
            commission_id: Some(commission_id),
            ..everything(scene.book_id())
        };
        let found = list(&scene, &scene.owner, request).await.unwrap();
        assert_eq!(found.meta.total, 1);
    }

    #[tokio::test]
    async fn a_book_the_person_cannot_open_does_not_exist() {
        let scene = Scene::new();
        let personal = scene.personal.book.book_id;
        for person in [&scene.company_member, &owner(Uuid::now_v7())] {
            let refused = list(&scene, person, everything(personal)).await;
            assert_eq!(status(refused), 404);
        }
    }
}
