use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Date;

use super::DevelopmentDesk;
use crate::application::repositories::traits::{DevelopmentFilter, StoredDevelopment};
use crate::application::usecases::property::READ;
use crate::application::usecases::property::list::check_ranges;
use crate::enterprise::value_objects::text;

fn checked(filter: DevelopmentFilter) -> Result<DevelopmentFilter, UseCaseError> {
    let filter = DevelopmentFilter {
        text: text::line("text", filter.text, text::TITLE)?,
        state: text::state(filter.state)?,
        city: text::line("city", filter.city, text::SHORT)?,
        district: text::line("district", filter.district, text::SHORT)?,
        ..filter
    };
    check_ranges(
        [filter.price_from, filter.price_to],
        filter.bedrooms_from,
        [&filter.state, &filter.city, &filter.district],
    )?;
    Ok(filter)
}

pub struct ListDevelopmentsRequest {
    pub page: PageRequest,
    pub filter: DevelopmentFilter,
}

pub struct ListDevelopmentsResponse {
    pub data: Vec<StoredDevelopment>,
    pub today: Date,
    pub meta: PageMeta,
}

pub struct ListDevelopmentsUseCase {
    desk: DevelopmentDesk,
}

impl ListDevelopmentsUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListDevelopmentsRequest,
    ) -> Result<ListDevelopmentsResponse, UseCaseError> {
        actor.require(READ)?;

        let filter = checked(request.filter)?;
        let today = clock::business_date(clock::now());
        let (data, total) = self
            .desk
            .development_repository
            .list(actor.workspace_id(), &filter, today, request.page)
            .await?;
        Ok(ListDevelopmentsResponse {
            data,
            today,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, everything, status};
    use super::*;

    #[tokio::test]
    async fn each_account_lists_its_own_and_a_wrong_choice_is_named() {
        let scene = Scene::new();
        scene.registered(&scene.owner).await;
        let use_case = ListDevelopmentsUseCase::new(scene.desk());
        let list = |actor, filter| {
            let page = PageRequest::default();
            use_case.handle(actor, ListDevelopmentsRequest { page, filter })
        };
        let found = list(&scene.broker, everything()).await.unwrap();
        assert_eq!((found.data.len(), found.meta.total), (1, 1));
        let nothing = list(&scene.stranger, everything()).await.unwrap();
        assert!(nothing.data.is_empty());
        assert_eq!(status(list(&scene.finance, everything()).await), 403);

        let city = || Some("Goiânia".to_string());
        for (field, wrong) in [
            (
                "state",
                DevelopmentFilter {
                    city: city(),
                    ..everything()
                },
            ),
            (
                "bedrooms_from",
                DevelopmentFilter {
                    bedrooms_from: Some(6),
                    ..everything()
                },
            ),
            (
                "price_to",
                DevelopmentFilter {
                    price_from: Some(2),
                    price_to: Some(1),
                    ..everything()
                },
            ),
        ] {
            let refused = list(&scene.owner, wrong).await.err().unwrap();
            assert_eq!(refused.body().error.field.as_deref(), Some(field));
        }
    }
}
