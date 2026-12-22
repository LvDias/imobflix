use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{ChargeDesk, ChargeDetails};
use crate::enterprise::entities::{Book, RecurringCharge};

pub struct ListChargeNoticesRequest {
    pub today: Date,
    pub page: PageRequest,
}

pub struct ListChargeNoticesResponse {
    pub data: Vec<(Book, ChargeDetails)>,
    pub meta: PageMeta,
    pub books: Vec<(Book, usize)>,
}

pub struct ListChargeNoticesUseCase {
    desk: ChargeDesk,
}

impl ListChargeNoticesUseCase {
    pub fn new(desk: ChargeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListChargeNoticesRequest,
    ) -> Result<ListChargeNoticesResponse, UseCaseError> {
        let workspace_id = actor.workspace_id();
        let books = self.desk.book_access.list(actor).await?;
        let book_ids: Vec<Uuid> = books.iter().map(Book::id).collect();
        let mut charges = self
            .desk
            .charge_repository
            .list(workspace_id, &book_ids)
            .await?;
        charges.retain(|charge| charge.data().gives_notice(request.today));
        charges.sort_by_key(|charge| (charge.data().next_due_date(), charge.id()));

        let total = charges.len() as u64;
        let counts = books.iter().map(|book| {
            let of_book = charges
                .iter()
                .filter(|charge| charge.book_id() == book.id());
            (book.clone(), of_book.count())
        });
        let counts = counts.collect();
        let shown: Vec<RecurringCharge> = charges
            .into_iter()
            .skip(usize::try_from(request.page.offset()).unwrap_or(usize::MAX))
            .take(request.page.per_page as usize)
            .collect();
        let people = self.desk.people(workspace_id).await?;
        let mut data = Vec::new();
        for book in &books {
            let of_book = shown.iter().filter(|charge| charge.book_id() == book.id());
            let details = self
                .desk
                .details(
                    &people,
                    book.id(),
                    request.today,
                    of_book.cloned().collect(),
                )
                .await?;
            data.extend(details.into_iter().map(|details| (book.clone(), details)));
        }
        data.sort_by_key(|(_, details)| (details.next_due_date, details.charge.id()));
        Ok(ListChargeNoticesResponse {
            data,
            meta: request.page.meta(total),
            books: counts,
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::charge::scene::{Scene, TODAY, status};
    use crate::enterprise::entities::ChargeData;
    use crate::test_support::{actor, owner};

    fn request(per_page: u32) -> ListChargeNoticesRequest {
        ListChargeNoticesRequest {
            today: TODAY,
            page: PageRequest { page: 1, per_page },
        }
    }

    #[tokio::test]
    async fn each_person_counts_and_sees_the_notices_of_the_books_they_open() {
        let scene = Scene::new();
        let late = |month: u8, data: ChargeData| ChargeData {
            paid_until: Some(
                Date::from_calendar_date(2025, month.try_into().unwrap(), 10).unwrap(),
            ),
            ..data
        };
        let newer = scene.store(late(11, scene.data()));
        let older = scene.store(late(9, scene.personal_data()));
        let oldest = scene.store(late(8, scene.data()));
        for silent in [
            ChargeData {
                is_active: false,
                ..late(9, scene.data())
            },
            ChargeData {
                notify: false,
                ..late(9, scene.data())
            },
            ChargeData {
                ended_on: Some(date!(2026 - 01 - 01)),
                ..late(9, scene.data())
            },
            scene.data(),
        ] {
            scene.store(silent);
        }

        let use_case = ListChargeNoticesUseCase::new(scene.desk.clone());
        let everything = use_case.handle(&scene.owner, request(2)).await.unwrap();
        let ids = |response: &ListChargeNoticesResponse| -> Vec<Uuid> {
            response
                .data
                .iter()
                .map(|(_, row)| row.charge.id())
                .collect()
        };
        assert_eq!(ids(&everything), [oldest.id(), older.id()]);
        assert_eq!(everything.meta.total, 3);
        let counts: Vec<_> = everything
            .books
            .iter()
            .map(|(book, count)| (book.name(), *count))
            .collect();
        assert_eq!(counts, [("Empresa", 2), ("Pessoal", 1)]);

        let company = use_case.handle(&scene.company_member, request(20)).await;
        let company = company.unwrap();
        assert_eq!(ids(&company), [oldest.id(), newer.id()]);
        assert_eq!((company.meta.total, company.books.len()), (2, 1));
        let stranger = use_case.handle(&owner(Uuid::now_v7()), request(20)).await;
        assert_eq!(stranger.unwrap().meta.total, 0);
        let refused = actor(scene.owner.workspace_id(), &["audit:read"]);
        assert_eq!(status(use_case.handle(&refused, request(20)).await), 403);
    }
}
