use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use uuid::Uuid;

use super::RentalDesk;
use crate::application::repositories::traits::RentedProperty;
use crate::application::usecases::property::{READ, require_documents};
use crate::enterprise::entities::{RentalNotice, RentalNoticeKind};
use crate::enterprise::value_objects::rental_math::plus_months;

pub struct ListRentalNoticesRequest {
    pub page: PageRequest,
}

pub struct NoticedRental {
    pub property: RentedProperty,
    pub rental_id: Uuid,
    pub rental_version: i64,
    pub notice: RentalNotice,
}

pub struct ListRentalNoticesResponse {
    pub data: Vec<NoticedRental>,
    pub meta: PageMeta,
}

pub struct ListRentalNoticesUseCase {
    desk: RentalDesk,
}

impl ListRentalNoticesUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    /// Whoever does not read the contract gets only the ones of the end, and only they count.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRentalNoticesRequest,
    ) -> Result<ListRentalNoticesResponse, UseCaseError> {
        actor.require(READ)?;
        let reads_contract = require_documents(actor).is_ok();

        let today = clock::business_date(clock::now());
        // The notice of a renewal is the earliest one, a year before the end.
        let until = plus_months(today, 12);
        let rentals = self
            .desk
            .rental_repository
            .list_with_dates_until(actor.workspace_id(), until)
            .await?;
        // shortcut: reads every rental near a date, page by page in the database past a few thousand
        let mut all: Vec<_> = rentals
            .into_iter()
            .flat_map(|(property, rental)| {
                let (rental_id, rental_version) = (rental.record().id, rental.record().version);
                rental
                    .notices(today)
                    .into_iter()
                    .map(move |notice| NoticedRental {
                        property: property.clone(),
                        rental_id,
                        rental_version,
                        notice,
                    })
            })
            .filter(|one| reads_contract || one.notice.kind == RentalNoticeKind::End)
            .collect();
        all.sort_by_key(|one| (one.notice.date, one.rental_id));
        let total = u64::try_from(all.len()).unwrap_or(u64::MAX);
        let page = request.page;
        let offset = usize::try_from(page.offset()).unwrap_or(usize::MAX);
        let limit = usize::try_from(page.limit()).unwrap_or(usize::MAX);
        Ok(ListRentalNoticesResponse {
            data: all.into_iter().skip(offset).take(limit).collect(),
            meta: page.meta(total),
        })
    }
}
