use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Duration;

use crate::application::repositories::traits::{BirthdayContact, ContactRepository};

const DAYS_AHEAD: Duration = Duration::days(30);

pub struct ListBirthdaysRequest {
    pub page: PageRequest,
}

pub struct ListBirthdaysResponse {
    pub data: Vec<BirthdayContact>,
    pub meta: PageMeta,
}

pub struct ListBirthdaysUseCase {
    contact_repository: Arc<dyn ContactRepository>,
}

impl ListBirthdaysUseCase {
    pub fn new(contact_repository: Arc<dyn ContactRepository>) -> Self {
        Self { contact_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListBirthdaysRequest,
    ) -> Result<ListBirthdaysResponse, UseCaseError> {
        actor.require("customer:read")?;

        let today = clock::business_date(clock::now());
        let (data, total) = self
            .contact_repository
            .list_birthdays(
                actor.workspace_id(),
                today,
                today + DAYS_AHEAD,
                request.page,
            )
            .await?;

        Ok(ListBirthdaysResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::entities::{Contact, ContactData};
    use crate::enterprise::value_objects::birthday;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn shows_from_today_to_thirty_days_ahead_for_who_reads_customers() {
        let workspace_id = Uuid::now_v7();
        let today = clock::business_date(clock::now());
        let born = |days: i64| {
            let on = today + Duration::days(days);
            let data = ContactData {
                name: format!("{days}"),
                birth_date: Some(birthday::in_year(on, on.year() - 40)),
                ..full_contact_data()
            };
            Contact::new(workspace_id, data, clock::now()).unwrap()
        };
        let repository = [-1, 0, 30, 32]
            .into_iter()
            .fold(InMemoryContactRepository::default(), |all, days| {
                all.with(&born(days))
            });
        let use_case = ListBirthdaysUseCase::new(Arc::new(repository));
        let request = || ListBirthdaysRequest {
            page: PageRequest::default(),
        };

        let reader = actor(workspace_id, &["customer:read"]);
        let found = use_case.handle(&reader, request()).await.unwrap();
        let names: Vec<&str> = found.data.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["0", "30"]);
        assert_eq!(found.meta.total, 2);

        let finance = actor(workspace_id, &["finance:access"]);
        let refused = use_case.handle(&finance, request()).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
