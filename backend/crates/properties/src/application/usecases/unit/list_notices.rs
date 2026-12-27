use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Duration;

use super::{UnitDesk, UnitView};
use crate::application::usecases::property::READ;
use crate::enterprise::entities::UnitSituation;

const NOTICE: Duration = Duration::hours(24);

pub struct ListReservationNoticesRequest {
    pub page: PageRequest,
}

pub struct ListReservationNoticesResponse {
    /// With the name of the development.
    pub data: Vec<(UnitView, String)>,
    pub meta: PageMeta,
}

pub struct ListReservationNoticesUseCase {
    desk: UnitDesk,
}

impl ListReservationNoticesUseCase {
    pub fn new(desk: UnitDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListReservationNoticesRequest,
    ) -> Result<ListReservationNoticesResponse, UseCaseError> {
        actor.require(READ)?;

        // shortcut: reads every open reservation of the account, because only customers knows which deals ended;
        // ask customers by page when an account has thousands of them.
        let reserved = self.desk.unit_repository.list_reserved(actor).await?;
        let now = clock::now();
        let is_noticed = |ends_at| ends_at <= now + NOTICE;
        let mut noticed = reserved;
        noticed.retain(|one| match one.unit.situation(now) {
            UnitSituation::DealEnded => true,
            UnitSituation::Expired | UnitSituation::Reserved => {
                let reservation = one.unit.record().reservation;
                reservation.is_some_and(|reservation| is_noticed(reservation.ends_at))
            }
            UnitSituation::Available | UnitSituation::Sold => false,
        });
        let meta = request.page.meta(noticed.len() as u64);
        let (offset, limit) = (request.page.offset(), request.page.limit());
        let page = noticed
            .into_iter()
            .skip(usize::try_from(offset).unwrap_or(usize::MAX))
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .map(|one| {
                let unit = one.unit;
                (UnitView { unit, now }, one.development_name)
            });
        Ok(ListReservationNoticesResponse {
            data: page.collect(),
            meta,
        })
    }
}
